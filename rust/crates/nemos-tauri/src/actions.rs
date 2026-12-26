// Nemos acting on the computer (#162): the "act-*" orders of nemos-core's pc.rs.
// Every order is checked again here: the target window must belong to the allowed app, sensitive windows and
// password fields are refused, keys come from a closed list. Ctrl + Alt + Esc stops everything.
// One thread runs the orders, one at a time: it owns the listed buttons, which only live there.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use crate::screen::blocked;
use crate::ui;
use crate::win::{self, El, Ui, Win, RECT};
use serde_json::{json, Value};
use tauri::AppHandle;

const MAX_CONTROLS: usize = 150;
const MAX_ROWS: usize = 60;

/// Raised by every emergency stop: an order started before it lets go.
static STOPS: AtomicU64 = AtomicU64::new(0);
/// Raised by every order: a guide, which waits for the user, gives way to it.
static ORDERS: AtomicU64 = AtomicU64::new(0);

struct Job {
    cmd: String,
    msg: Value,
    stops: u64,
    order: u64,
}

impl Job {
    fn stopped(&self) -> bool {
        STOPS.load(Ordering::SeqCst) != self.stops
    }
    fn replaced(&self) -> bool {
        self.stopped() || ORDERS.load(Ordering::SeqCst) != self.order
    }
    fn text(&self, k: &str) -> &str {
        self.msg.get(k).and_then(Value::as_str).unwrap_or("")
    }
    fn number(&self, k: &str) -> u64 {
        self.msg.get(k).and_then(Value::as_u64).unwrap_or(0)
    }
    fn has(&self, k: &str, proc: &str) -> bool {
        let list = self.msg.get(k).and_then(Value::as_array);
        list.is_some_and(|a| a.iter().any(|x| x.as_str() == Some(proc)))
    }
}

pub fn handle(app: &AppHandle, cmd: &str, msg: &Value) {
    if cmd == "act-stop" {
        STOPS.fetch_add(1, Ordering::SeqCst);
        win::release_modifiers();
        return;
    }
    static JOBS: OnceLock<Sender<Job>> = OnceLock::new();
    let jobs = JOBS.get_or_init(|| {
        let (tx, rx) = channel();
        let app = app.clone();
        std::thread::spawn(move || work(app, rx));
        tx
    });
    let _ = jobs.send(Job {
        cmd: cmd.to_owned(),
        msg: msg.clone(),
        stops: STOPS.load(Ordering::SeqCst),
        order: ORDERS.fetch_add(1, Ordering::SeqCst) + 1,
    });
}

pub enum PrintError {
    /// No printer has that name.
    Printer,
    /// Nothing here can print that file.
    App,
}

struct Ctl {
    kind: &'static str,
    name: String,
    el: El,
}

struct Hands {
    app: AppHandle,
    ui: Ui,
    /// The last list: a click by number goes to that very element, refused if its name or kind changed meanwhile.
    listed: Vec<Ctl>,
    list: String,
    window: Option<Win>,
}

type Answer = Result<Value, String>;

fn work(app: AppHandle, jobs: Receiver<Job>) {
    let mut hands = Ui::new().map(|ui| Hands {
        app,
        ui,
        listed: Vec::new(),
        list: String::new(),
        window: None,
    });
    for job in jobs {
        let answer = match &mut hands {
            Ok(h) => h.run(&job),
            Err(e) => Err(e.clone()),
        };
        let mut d = answer.unwrap_or_else(|e| match serde_json::from_str::<Value>(&e) {
            // an error that comes with the names close to the one asked for
            Ok(v) if v.is_object() => v,
            _ => json!({ "error": e }),
        });
        d["id"] = job.msg["id"].clone();
        nemos_core::pc::result(d);
    }
}

fn is_field(kind: &str) -> bool {
    matches!(kind, "edit" | "document" | "combo")
}

fn same_name(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// Exactly that name, once. Otherwise the ones that come close: never "the first that looks like it".
fn find_by_name(all: &[(bool, &str)], name: &str, field: bool) -> Result<usize, Vec<usize>> {
    let side = || {
        let named = all.iter().enumerate();
        named.filter(move |(_, (f, n))| *f == field && !n.is_empty())
    };
    let exact: Vec<usize> = side()
        .filter(|(_, (_, n))| same_name(n, name))
        .map(|(i, _)| i)
        .collect();
    match exact[..] {
        [one] => Ok(one),
        [] => {
            let wanted = name.trim().to_lowercase();
            Err(side()
                .filter(|(_, (_, n))| !wanted.is_empty() && n.to_lowercase().contains(&wanted))
                .map(|(i, _)| i)
                .collect())
        }
        _ => Err(exact),
    }
}

impl Hands {
    fn l(&self, fr: &str, en: &str) -> String {
        ui::l(&self.app, fr, en)
    }

    fn run(&mut self, job: &Job) -> Answer {
        if job.stopped() {
            return Err(self.stopped());
        }
        if !matches!(job.cmd.as_str(), "act-print" | "act-clipboard") {
            let typing = job.cmd == "act-window"
                || matches!(job.text("op"), "ecrire" | "touche" | "defiler");
            // before anything else: the system may ask the user, in a window of its own
            win::prepare(typing).map_err(|(fr, en)| self.l(fr, en))?;
        }
        match job.cmd.as_str() {
            "act-print" => self.print(job),
            "act-read" => self.read_window(),
            "act-clipboard" => self.read_clipboard(),
            "act-input" => self.input(job),
            "act-controls" => self.list_controls(job),
            "act-guide" => self.guide(job),
            "act-window" => self.type_draft(job),
            _ => Err(self.l("Action inconnue.", "Unknown action.")),
        }
    }

    fn stopped(&self) -> String {
        self.l("Action arrêtée.", "Action stopped.")
    }
    fn changed(&self) -> String {
        self.l(
            "Ce bouton a changé entre-temps : rien n'a été cliqué. Redemande-moi.",
            "This button changed meanwhile: nothing was clicked. Ask me again.",
        )
    }
    fn not_open(&self, proc: &str) -> String {
        self.l(
            &format!("L'appli « {proc} » n'est pas ouverte."),
            &format!("The app “{proc}” isn't open."),
        )
    }
    fn failed(&self, e: String) -> String {
        self.l(
            &format!("L'action a échoué ({e})."),
            &format!("The action failed ({e})."),
        )
    }

    // ---- print ----

    fn print(&self, job: &Job) -> Answer {
        let copies = job.number("copies").clamp(1, 5);
        for i in 0..copies {
            if job.stopped() {
                return Err(self.l("Impression arrêtée.", "Printing stopped."));
            }
            win::print(job.text("file"), job.text("printer")).map_err(|e| match e {
                PrintError::Printer => self.l("Imprimante inconnue : redemande sans préciser d'imprimante, ou avec son nom exact.", "Unknown printer: ask again without naming one, or with its exact name."),
                PrintError::App => self.l("Aucune appli de ce PC ne sait imprimer ce document directement : ouvre-le et imprime-le toi-même.", "No app on this PC can print this document directly: open it and print it yourself."),
            })?;
            if i + 1 < copies {
                std::thread::sleep(Duration::from_millis(2500));
            }
        }
        Ok(
            json!({ "ok": true, "message": self.l(&format!("Envoyé à l'impression ({copies})."), &format!("Sent to the printer ({copies}).")) }),
        )
    }

    // ---- reading ----

    /// The window of the app asked for, or the one the user is on; never a sensitive one.
    fn window_for(&self, proc: &str) -> Result<Win, String> {
        let h = if proc.is_empty() {
            win::target()
        } else {
            win::find_app_window(proc)
        };
        let h = h.ok_or_else(|| {
            if proc.is_empty() {
                self.l(
                    "Je ne sais pas encore quelle fenêtre lire : clique sur la fenêtre, puis redemande-moi.",
                    "I don't know which window to read yet: click the window, then ask again.",
                )
            } else {
                self.not_open(proc)
            }
        })?;
        match blocked(&self.app, h) {
            Some(e) => Err(e),
            None => Ok(h),
        }
    }

    fn read_window(&self) -> Answer {
        let h = self.window_for("")?;
        let text = self.ui.text(&self.app, h).map_err(|e| self.failed(e))?;
        let text: String = text.chars().take(8000).collect();
        Ok(json!({ "ok": true, "title": win::title(h), "app": win::process(h), "text": text }))
    }

    fn read_clipboard(&self) -> Answer {
        let text = win::clipboard(&self.app);
        if text.is_empty() {
            return Err(self.l(
                "Le presse-papiers ne contient pas de texte.",
                "The clipboard holds no text.",
            ));
        }
        let text: String = text.chars().take(8000).collect();
        Ok(json!({ "ok": true, "title": self.l("Presse-papiers", "Clipboard"), "text": text }))
    }

    // ---- the buttons and fields of a window (#525) ----

    fn scan(&self, h: Win, job: &Job) -> Vec<Ctl> {
        let mut out = Vec::new();
        let (mut rows, mut unnamed) = (0, 0);
        // an open menu first: it is what the user is looking at
        for w in win::popups(h).into_iter().chain([h]) {
            if blocked(&self.app, w).is_some() {
                continue;
            }
            self.ui.controls(w, &mut |el, kind| {
                if out.len() >= MAX_CONTROLS || job.stopped() {
                    return false;
                }
                if kind == "item" {
                    rows += 1;
                    if rows > MAX_ROWS {
                        return true;
                    }
                }
                // the cells of a file list are read-only "fields"
                if kind == "edit" && self.ui.read_only(&el) {
                    return true;
                }
                let name = self.ui.name_of(&el);
                if name.is_empty() {
                    unnamed += 1;
                    if unnamed > 15 {
                        return true;
                    }
                }
                out.push(Ctl { kind, name, el });
                true
            });
        }
        out
    }

    fn same(&self, c: &Ctl) -> bool {
        self.ui.kind_now(&c.el) == Some(c.kind) && self.ui.name_of(&c.el) == c.name
    }

    fn list_controls(&mut self, job: &Job) -> Answer {
        let h = self.window_for(job.text("app"))?;
        self.refuse_never(job, h)?;
        let names = win::names(h);
        // the name the settings know it by
        let proc = names
            .iter()
            .find(|n| *n == job.text("app") || job.has("allowed", n))
            .or(names.first())
            .cloned()
            .unwrap_or_default();
        self.listed = self.scan(h, job);
        self.list = job.text("id").to_owned();
        self.window = Some(h);
        let items: Vec<Value> = self
            .listed
            .iter()
            .enumerate()
            .map(|(i, c)| json!({ "n": i + 1, "kind": c.kind, "name": c.name }))
            .collect();
        Ok(
            json!({ "ok": true, "title": win::title(h), "app": proc, "list": self.list, "items": items }),
        )
    }

    fn refuse_never(&self, job: &Job, h: Win) -> Result<(), String> {
        if !win::names(h).iter().any(|n| job.has("never", n)) {
            return Ok(());
        }
        Err(self.l(
            "Refusé : cette appli est dans ta liste « Jamais ».",
            "Refused: this app is in your “Never” list.",
        ))
    }

    // ---- keyboard and clicks, inside one allowed app ----

    fn input(&mut self, job: &Job) -> Answer {
        let mut proc = job.text("app").to_owned();
        let (op, text, n) = (job.text("op"), job.text("text"), job.number("n") as usize);
        let mut window = None;
        if job.msg.get("active") == Some(&json!(true)) {
            // a simple order (#528) goes to the window the user was in, if its app is allowed
            window = win::target();
            let names = window.map(win::names).unwrap_or_default();
            if names.is_empty() {
                return Err(self.l(
                    "Je ne sais pas encore dans quelle fenêtre agir : clique dessus, puis redemande-moi.",
                    "I don't know which window to act in yet: click it, then ask again.",
                ));
            }
            let allowed = names.iter().find(|n| job.has("allowed", n));
            proc = allowed.unwrap_or(&names[0]).clone();
            if allowed.is_none() {
                return Err(self.l(
                    &format!("« {proc} » n'est pas une appli autorisée : ajoute-la dans Réglages > Créateurs et plugins > Contrôle de l'ordinateur."),
                    &format!("“{proc}” isn't an allowed app: add it in Settings > Computer control."),
                ));
            }
        }
        if proc.is_empty() {
            return Err(self.l("Appli refusée.", "App refused."));
        }
        if n > 0 {
            let still = self.list == job.text("list")
                && self
                    .window
                    .is_some_and(|h| win::exists(h) && win::names(h).contains(&proc))
                && self.listed.get(n - 1).is_some_and(|c| self.same(c));
            if !still {
                return Err(self.changed());
            }
            window = self.window;
        }
        let h = window
            .or_else(|| win::find_app_window(&proc))
            .ok_or_else(|| self.not_open(&proc))?;
        if let Some(e) = blocked(&self.app, h) {
            return Err(e);
        }
        // under Wayland no window can be brought to the front, and a control is used without it
        let direct = matches!(op, "cliquer" | "remplir") && !win::sees_windows();
        // already in front, or one of its menus is: activating the window would close the menu
        let front = win::foreground();
        if !direct && front != h && !win::popups(h).contains(&front) {
            win::activate(h);
            std::thread::sleep(Duration::from_millis(250));
        }
        // checked again right before the gesture: the window in front must still be the allowed app
        let front = win::foreground();
        if !direct && (!win::names(front).contains(&proc) || blocked(&self.app, front).is_some()) {
            return Err(self.l(
                "La fenêtre au premier plan n'est pas l'appli autorisée : action annulée.",
                "The window in front isn't the allowed app: action cancelled.",
            ));
        }
        if job.stopped() {
            return Err(self.stopped());
        }
        let message = match op {
            "ecrire" => {
                self.refuse_password_focus()?;
                if !win::type_text(&self.app, text, || {
                    !job.stopped() && win::foreground() == front
                }) {
                    return Err(self.interrupted(job));
                }
                self.l(
                    &format!("Texte écrit dans {proc}."),
                    &format!("Text typed in {proc}."),
                )
            }
            "touche" => {
                let key = job.text("key");
                let combo = key_combo(key)
                    .ok_or_else(|| self.l("Touche non autorisée.", "Key not allowed."))?;
                win::press(&combo);
                self.l(&format!("Touche {key}."), &format!("Key {key}."))
            }
            "defiler" => {
                win::press(&[if job.text("dir") == "haut" {
                    0x21
                } else {
                    0x22
                }]);
                self.l("Défilement.", "Scrolled.")
            }
            "cliquer" | "remplir" => self.use_control(job, h, n, op == "remplir", text)?,
            _ => return Err(self.l("Action inconnue.", "Unknown action.")),
        };
        Ok(json!({ "ok": true, "message": message }))
    }

    fn use_control(
        &self,
        job: &Job,
        h: Win,
        n: usize,
        fill: bool,
        text: &str,
    ) -> Result<String, String> {
        let wanted = job.text("control");
        let scanned;
        let c = if n > 0 {
            &self.listed[n - 1]
        } else {
            scanned = self.scan(h, job);
            let names: Vec<(bool, &str)> = scanned
                .iter()
                .map(|c| (is_field(c.kind), c.name.as_str()))
                .collect();
            match find_by_name(&names, wanted, fill) {
                Ok(i) => &scanned[i],
                Err(close)
                    if close.len() > 1 && close.iter().all(|i| same_name(names[*i].1, wanted)) =>
                {
                    return Err(self.l(
                        &format!("Plusieurs boutons s'appellent « {wanted} » : redemande avec la liste des boutons."),
                        &format!("Several buttons are called “{wanted}”: ask again with the list of buttons."),
                    ));
                }
                Err(close) => {
                    let mut near: Vec<&str> = close.iter().map(|i| names[*i].1).collect();
                    near.dedup();
                    near.truncate(6);
                    return Err(
                        json!({ "error": self.not_found(wanted), "near": near }).to_string()
                    );
                }
            }
        };
        let shown = if c.name.is_empty() {
            self.l(&format!("bouton n° {n}"), &format!("button no. {n}"))
        } else {
            c.name.clone()
        };
        if self.ui.is_password(&c.el) {
            return Err(self.l(
                "Refusé : champ de mot de passe.",
                "Refused: password field.",
            ));
        }
        if job.stopped() {
            return Err(self.stopped());
        }
        if fill {
            self.ui
                .fill(&c.el, text)
                .ok_or_else(|| {
                    self.l(
                        "Ce champ ne peut pas être rempli.",
                        "This field can't be filled.",
                    )
                })?
                .map_err(|e| self.failed(e))?;
            return Ok(self.l(
                &format!("Champ rempli : {shown}."),
                &format!("Field filled: {shown}."),
            ));
        }
        match self.ui.click(&c.el) {
            Some(Ok(())) => Ok(self.l(
                &format!("Clic sur « {shown} »."),
                &format!("Clicked “{shown}”."),
            )),
            Some(Err(e)) => Err(self.failed(e)),
            None => Err(self.l(
                &format!("« {shown} » ne se clique pas."),
                &format!("“{shown}” can't be clicked."),
            )),
        }
    }

    fn not_found(&self, name: &str) -> String {
        self.l(
            &format!("Je ne trouve pas « {name} » dans la fenêtre."),
            &format!("I can't find “{name}” in the window."),
        )
    }

    fn interrupted(&self, job: &Job) -> String {
        win::release_modifiers();
        if job.stopped() {
            return self.stopped();
        }
        self.l(
            "La fenêtre a changé pendant l'écriture : arrêt.",
            "The window changed while typing: stopped.",
        )
    }

    fn refuse_password_focus(&self) -> Result<(), String> {
        if !self.ui.password_focused() {
            return Ok(());
        }
        Err(self.l(
            "Refusé : Nemos n'écrit jamais dans un champ de mot de passe.",
            "Refused: Nemos never types into a password field.",
        ))
    }

    // ---- the Assistant (#251): its draft, in the window captured by Ctrl + click on the sphere ----

    fn type_draft(&self, job: &Job) -> Answer {
        let h = win::from_id(job.text("hwnd").parse().unwrap_or(0));
        if !win::exists(h) {
            return Err(self.l(
                "La fenêtre capturée n'est plus ouverte : refais Ctrl + clic sur la sphère.",
                "The captured window is no longer open: Ctrl + click the sphere again.",
            ));
        }
        if win::process(h) != job.text("app") {
            return Err(self.l(
                "La fenêtre a changé : refais Ctrl + clic sur la sphère.",
                "The window changed: Ctrl + click the sphere again.",
            ));
        }
        if let Some(e) = blocked(&self.app, h) {
            return Err(e);
        }
        win::activate(h);
        std::thread::sleep(Duration::from_millis(300));
        let front = win::foreground();
        if win::pid(front) != win::pid(h) {
            return Err(self.l(
                "La fenêtre capturée n'a pas pu passer au premier plan : action annulée.",
                "The captured window couldn't come to the front: action cancelled.",
            ));
        }
        self.refuse_password_focus()?;
        if !win::type_draft(&self.app, job.text("text"), || {
            !job.stopped() && win::foreground() == front
        }) {
            return Err(self.interrupted(job));
        }
        Ok(json!({ "ok": true, "message": self.l(
            "Brouillon écrit dans la fenêtre : relis-le avant de l'envoyer.",
            "Draft typed in the window: read it before sending.",
        ) }))
    }

    // ---- the guide (#526): circles the button, waits for the user's own click, goes on. It never clicks. ----

    fn guide(&mut self, job: &Job) -> Answer {
        if !win::sees_windows() {
            return Err(self.l(
                "Nemos ne peut pas entourer un bouton sous Wayland : ouvre une session X11 pour ce guide.",
                "Nemos can't circle a button on Wayland: open an X11 session for this guide.",
            ));
        }
        let h = self.window_for(job.text("app"))?;
        self.refuse_never(job, h)?;
        if win::foreground() != h {
            win::activate(h);
        }
        std::thread::sleep(Duration::from_millis(250));
        let r = self.guide_steps(job, h);
        ui::close_panel(&self.app, "guide");
        r
    }

    fn guide_steps(&self, job: &Job, h: Win) -> Answer {
        let none = Vec::new();
        let steps = job
            .msg
            .get("steps")
            .and_then(Value::as_array)
            .unwrap_or(&none);
        let total = job.number("of");
        for (i, step) in steps.iter().enumerate() {
            let get = |k: &str| step.get(k).and_then(Value::as_str).unwrap_or("");
            let (name, text) = (get("control"), get("text"));
            let n = step.get("n").and_then(Value::as_u64).unwrap_or(0) as usize;
            let known = (n > 0 && self.list == job.text("list"))
                .then(|| self.listed.get(n - 1))
                .flatten()
                .filter(|c| self.same(c));
            let mut scanned = Vec::new();
            let mut found = None;
            // a menu or a window takes a moment to open
            let until = Instant::now() + Duration::from_secs(8);
            while known.is_none() && found.is_none() && !job.replaced() && Instant::now() < until {
                scanned = self.scan(h, job);
                let names: Vec<(bool, &str)> = scanned
                    .iter()
                    .map(|c| (is_field(c.kind), c.name.as_str()))
                    .collect();
                found = find_by_name(&names, name, false)
                    .or_else(|_| find_by_name(&names, name, true))
                    .ok();
                if found.is_none() {
                    std::thread::sleep(Duration::from_millis(300));
                }
            }
            if job.replaced() {
                return Err(self.guide_stopped());
            }
            let Some(c) = known.or_else(|| scanned.get(found?)) else {
                if i == 0 {
                    return Err(self.not_found(name));
                }
                // the next screen is not the one expected: the model looks at it and goes on
                return Ok(
                    json!({ "ok": true, "again": true, "message": self.l(&format!("Étapes faites : {i}."), &format!("Steps done: {i}.")) }),
                );
            };
            let text = if total > 1 {
                format!("{}/{total}  {text}", i + 1)
            } else {
                text.to_owned()
            };
            self.wait_click(job, c, &text)?;
            ui::close_panel(&self.app, "guide");
            std::thread::sleep(Duration::from_millis(350));
        }
        Ok(json!({ "ok": true, "message": self.l("Guide terminé.", "Guide finished.") }))
    }

    fn guide_stopped(&self) -> String {
        self.l("Guide arrêté.", "Guide stopped.")
    }

    /// Ends once the user clicked inside the control (or used it from the keyboard: it is gone).
    fn wait_click(&self, job: &Job, c: &Ctl, text: &str) -> Result<(), String> {
        let until = Instant::now() + Duration::from_secs(180);
        let mut look = Instant::now();
        let mut r = RECT::default();
        // a button already held when the step starts does not count
        let (mut was_down, mut inside, mut missing) = (true, false, 0);
        while Instant::now() < until {
            if job.replaced() {
                return Err(self.guide_stopped());
            }
            let down = win::clicking();
            if down && !was_down {
                let (x, y) = win::mouse();
                inside = x >= r.left && x < r.right && y >= r.top && y < r.bottom;
            }
            if !down && was_down && inside {
                return Ok(());
            }
            was_down = down;
            if !down && Instant::now() >= look {
                look = Instant::now() + Duration::from_millis(400);
                let now = self.ui.rect(&c.el);
                if self.same(c) && now.right > now.left && now.bottom > now.top {
                    missing = 0;
                    r = now;
                    ui::circle(
                        &self.app,
                        (r.left, r.top, r.right - r.left, r.bottom - r.top),
                        text,
                    );
                } else {
                    missing += 1;
                    if missing >= 3 {
                        return Ok(());
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        Err(self.l(
            "Guide arrêté : pas de clic depuis 3 minutes.",
            "Guide stopped: no click for 3 minutes.",
        ))
    }
}

/// The closed list of keys (the names of nemos-core's `KEYS`).
fn key_combo(name: &str) -> Option<Vec<u16>> {
    let mut combo = Vec::new();
    for part in name.split('+') {
        combo.push(match part {
            "ctrl" => 0x11,
            "shift" => 0x10,
            "tab" => 0x09,
            "entree" => 0x0D,
            "echap" => 0x1B,
            "espace" => 0x20,
            "haut" => 0x26,
            "bas" => 0x28,
            "gauche" => 0x25,
            "droite" => 0x27,
            "pageup" => 0x21,
            "pagedown" => 0x22,
            "debut" => 0x24,
            "fin" => 0x23,
            "retour" => 0x08,
            _ if part.len() == 1 => u16::from(part.as_bytes()[0].to_ascii_uppercase()),
            _ => return None,
        });
    }
    nemos_core::local_tools::KEYS
        .contains(&name)
        .then_some(combo)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_allowed_key_exists_and_no_other() {
        for k in nemos_core::local_tools::KEYS {
            assert!(key_combo(k).is_some(), "{k}");
        }
        assert_eq!(key_combo("ctrl+shift+tab"), Some(vec![0x11, 0x10, 0x09]));
        assert_eq!(key_combo("ctrl+q"), None);
    }

    #[test]
    fn a_name_must_be_exact_and_unique() {
        let all = [
            (false, "OK"),
            (false, "Tout supprimer"),
            (false, "Copier"),
            (false, "copier "),
            (true, "Nom"),
        ];
        assert_eq!(find_by_name(&all, "ok", false), Ok(0));
        assert_eq!(find_by_name(&all, "supprimer", false), Err(vec![1]));
        assert_eq!(find_by_name(&all, "Copier", false), Err(vec![2, 3]));
        assert_eq!(find_by_name(&all, "Nom", false), Err(vec![]));
        assert_eq!(find_by_name(&all, "Nom", true), Ok(4));
    }
}
