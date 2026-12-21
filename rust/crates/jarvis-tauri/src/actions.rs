// Jarvis acting on the computer (#162): the "act-*" orders of jarvis-core's pc.rs.
// Every order is checked again here: the target window must belong to the allowed app, sensitive windows and
// password fields are refused, keys come from a closed list. Ctrl + Alt + Esc stops everything.
// One thread runs the orders, one at a time: it owns the listed buttons, which only live there.

use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tauri::AppHandle;
use windows::core::{w, BOOL, HSTRING, PCWSTR};
use windows::Win32::Foundation::{HGLOBAL, HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Printing::{ClosePrinter, OpenPrinterW, PRINTER_HANDLE};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
    COINIT_MULTITHREADED,
};
use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::{ui, win};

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

struct Ctl {
    kind: &'static str,
    name: String,
    el: IUIAutomationElement,
}

struct Hands {
    app: AppHandle,
    uia: IUIAutomation,
    /// The last list: a click by number goes to that very element, refused if its name or kind changed meanwhile.
    listed: Vec<Ctl>,
    list: String,
    window: HWND,
}

type Answer = Result<Value, String>;

fn work(app: AppHandle, jobs: Receiver<Job>) {
    let uia: windows::core::Result<IUIAutomation> = unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
    };
    let mut hands = uia.map(|uia| Hands {
        app,
        uia,
        listed: Vec::new(),
        list: String::new(),
        window: HWND::default(),
    });
    for job in jobs {
        let answer = match &mut hands {
            Ok(h) => h.run(&job),
            Err(e) => Err(e.message()),
        };
        let mut d = answer.unwrap_or_else(|e| match serde_json::from_str::<Value>(&e) {
            // an error that comes with the names close to the one asked for
            Ok(v) if v.is_object() => v,
            _ => json!({ "error": e }),
        });
        d["id"] = job.msg["id"].clone();
        jarvis_core::pc::result(d);
    }
}

fn kind_of(control: UIA_CONTROLTYPE_ID) -> Option<&'static str> {
    KINDS.iter().find(|(id, _)| *id == control).map(|(_, k)| *k)
}

#[allow(non_upper_case_globals)]
const KINDS: [(UIA_CONTROLTYPE_ID, &str); 13] = [
    (UIA_ButtonControlTypeId, "button"),
    (UIA_SplitButtonControlTypeId, "button"),
    (UIA_MenuItemControlTypeId, "menu"),
    (UIA_TabItemControlTypeId, "tab"),
    (UIA_ListItemControlTypeId, "item"),
    (UIA_TreeItemControlTypeId, "item"),
    (UIA_DataItemControlTypeId, "item"),
    (UIA_HyperlinkControlTypeId, "link"),
    (UIA_CheckBoxControlTypeId, "check"),
    (UIA_RadioButtonControlTypeId, "radio"),
    (UIA_ComboBoxControlTypeId, "combo"),
    (UIA_EditControlTypeId, "edit"),
    (UIA_DocumentControlTypeId, "document"),
];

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

unsafe extern "system" fn collect(h: HWND, l: LPARAM) -> BOOL {
    unsafe { (*(l.0 as *mut Vec<HWND>)).push(h) };
    true.into()
}

fn visible_windows() -> Vec<HWND> {
    let mut all: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&mut all as *mut _ as isize));
        all.retain(|h| IsWindowVisible(*h).as_bool());
    }
    all
}

fn owner(h: HWND) -> Option<HWND> {
    unsafe { GetWindow(h, GW_OWNER) }
        .ok()
        .filter(|o| !o.is_invalid())
}

/// Menus and flyouts open in windows of their own: those of the same program that belong to h or have a menu's class.
fn popups(h: HWND) -> Vec<HWND> {
    let pid = win::pid(h);
    let mut found = visible_windows();
    found.retain(|w| {
        let c = win::class(*w);
        *w != h
            && win::pid(*w) == pid
            && !win::is_shell_frame(&c)
            && (owner(*w) == Some(h)
                || c == "#32768"
                || c == "DropDown"
                || c.starts_with("Xaml_WindowedPopup")
                || c.contains("PopupWindowSiteBridge"))
    });
    found.truncate(6);
    found
}

fn find_app_window(proc: &str) -> Option<HWND> {
    if let Some(h) = win::target().filter(|h| win::process(*h) == proc) {
        return Some(h);
    }
    if proc == "explorer" {
        // its first window is the taskbar
        return unsafe { FindWindowW(w!("CabinetWClass"), None) }.ok();
    }
    visible_windows()
        .into_iter()
        .find(|h| owner(*h).is_none() && !win::title(*h).is_empty() && win::process(*h) == proc)
}

impl Hands {
    fn l(&self, fr: &str, en: &str) -> String {
        ui::l(&self.app, fr, en)
    }

    fn run(&mut self, job: &Job) -> Answer {
        if job.stopped() {
            return Err(self.stopped());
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
    fn failed(&self, e: windows::core::Error) -> String {
        self.l(
            &format!("L'action a échoué ({}).", e.message()),
            &format!("The action failed ({}).", e.message()),
        )
    }

    // ---- print, through the file's own "print" verb ----

    fn print(&self, job: &Job) -> Answer {
        let (file, printer) = (HSTRING::from(job.text("file")), job.text("printer"));
        if !printer.is_empty() {
            let mut p = PRINTER_HANDLE::default();
            unsafe {
                OpenPrinterW(&HSTRING::from(printer), &mut p, None)
                    .map_err(|_| self.l("Imprimante inconnue : redemande sans préciser d'imprimante, ou avec son nom exact.", "Unknown printer: ask again without naming one, or with its exact name."))?;
                let _ = ClosePrinter(p);
            }
        }
        let verb = if printer.is_empty() {
            w!("print")
        } else {
            w!("printto")
        };
        let args = HSTRING::from(format!("\"{printer}\""));
        let copies = job.number("copies").clamp(1, 5);
        for i in 0..copies {
            if job.stopped() {
                return Err(self.l("Impression arrêtée.", "Printing stopped."));
            }
            let with = if printer.is_empty() {
                PCWSTR::null()
            } else {
                PCWSTR(args.as_ptr())
            };
            // the shell wants a single-threaded apartment, this thread is not one
            let (file, verb, with) = (file.clone(), verb.0 as usize, with.0 as usize);
            let done = std::thread::scope(|s| {
                s.spawn(move || unsafe {
                    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                    let (verb, with) = (PCWSTR(verb as *const u16), PCWSTR(with as *const u16));
                    ShellExecuteW(None, verb, &file, with, None, SW_HIDE).0 as isize
                })
                .join()
                .unwrap_or(0)
            });
            if done <= 32 {
                return Err(self.l("Aucune appli de ce PC ne sait imprimer ce document directement : ouvre-le et imprime-le toi-même.", "No app on this PC can print this document directly: open it and print it yourself."));
            }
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
    fn window_for(&self, proc: &str) -> Result<HWND, String> {
        let h = if proc.is_empty() {
            win::target()
        } else {
            find_app_window(proc)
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
        match win::blocked(&self.app, h) {
            Some(e) => Err(e),
            None => Ok(h),
        }
    }

    fn read_window(&self) -> Answer {
        let h = self.window_for("")?;
        let root = unsafe { self.uia.ElementFromHandle(h) }.map_err(|e| self.failed(e))?;
        let (text, _) = win::read_text(&self.app, &self.uia, &root);
        let text: String = text.chars().take(8000).collect();
        Ok(json!({ "ok": true, "title": win::title(h), "app": win::process(h), "text": text }))
    }

    fn read_clipboard(&self) -> Answer {
        const CF_UNICODETEXT: u32 = 13;
        let text = unsafe {
            let read = || -> windows::core::Result<String> {
                let data = HGLOBAL(GetClipboardData(CF_UNICODETEXT)?.0);
                let p = GlobalLock(data) as *const u16;
                if p.is_null() {
                    return Err(windows::core::Error::from_thread());
                }
                let text = String::from_utf16_lossy(PCWSTR(p).as_wide());
                let _ = GlobalUnlock(data);
                Ok(text)
            };
            OpenClipboard(None).and_then(|_| {
                let text = read();
                let _ = CloseClipboard();
                text
            })
        };
        let text = text.unwrap_or_default();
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

    /// The label a person would use: the name, else the label beside a field, else the tooltip.
    fn name_of(&self, el: &IUIAutomationElement) -> String {
        let clean = |b: windows::core::Result<windows::core::BSTR>| {
            let s = b.map(|s| s.to_string()).unwrap_or_default();
            s.split_whitespace().collect::<Vec<_>>().join(" ")
        };
        unsafe {
            let mut t = clean(el.CurrentName());
            if t.is_empty() {
                t = clean(el.CurrentLabeledBy().and_then(|l| l.CurrentName()));
            }
            if t.is_empty() {
                t = clean(el.CurrentHelpText());
            }
            t.chars().take(120).collect()
        }
    }

    /// What can be used now, password fields left out altogether; a field is listed by its label, never with what it holds.
    fn usable(&self) -> windows::core::Result<IUIAutomationCondition> {
        unsafe {
            let is = |p, v: VARIANT| self.uia.CreatePropertyCondition(p, &v);
            let mut kinds = is(UIA_ControlTypePropertyId, KINDS[0].0 .0.into())?;
            for (id, _) in &KINDS[1..] {
                kinds = self
                    .uia
                    .CreateOrCondition(&kinds, &is(UIA_ControlTypePropertyId, id.0.into())?)?;
            }
            for (p, v) in [
                (UIA_IsOffscreenPropertyId, false),
                (UIA_IsEnabledPropertyId, true),
                (UIA_IsPasswordPropertyId, false),
            ] {
                kinds = self.uia.CreateAndCondition(&kinds, &is(p, v.into())?)?;
            }
            Ok(kinds)
        }
    }

    fn scan(&self, h: HWND, job: &Job) -> Vec<Ctl> {
        let mut out = Vec::new();
        let Ok(usable) = self.usable() else {
            return out;
        };
        let (mut rows, mut unnamed) = (0, 0);
        // an open menu first: it is what the user is looking at
        for w in popups(h).into_iter().chain([h]) {
            if win::blocked(&self.app, w).is_some() {
                continue;
            }
            let found = unsafe {
                self.uia
                    .ElementFromHandle(w)
                    .and_then(|root| root.FindAll(TreeScope_Descendants, &usable))
            };
            let Ok(found) = found else { continue };
            for i in 0..unsafe { found.Length() }.unwrap_or(0).min(3000) {
                if out.len() >= MAX_CONTROLS || job.stopped() {
                    return out;
                }
                let Ok(el) = (unsafe { found.GetElement(i) }) else {
                    continue;
                };
                let Some(kind) = unsafe { el.CurrentControlType() }.ok().and_then(kind_of) else {
                    continue;
                };
                if kind == "item" {
                    rows += 1;
                    if rows > MAX_ROWS {
                        continue;
                    }
                }
                // the cells of a file list are read-only "fields"
                if kind == "edit" && value_of(&el).is_some_and(|(_, read_only)| read_only) {
                    continue;
                }
                let name = self.name_of(&el);
                if name.is_empty() {
                    unnamed += 1;
                    if unnamed > 15 {
                        continue;
                    }
                }
                out.push(Ctl { kind, name, el });
            }
        }
        out
    }

    fn same(&self, c: &Ctl) -> bool {
        unsafe {
            c.el.CurrentControlType().ok().and_then(kind_of) == Some(c.kind)
                && c.el.CurrentIsEnabled().is_ok_and(|b| b.as_bool())
                && c.el.CurrentIsOffscreen().is_ok_and(|b| !b.as_bool())
                && !win::is_password(&c.el)
                && self.name_of(&c.el) == c.name
        }
    }

    fn list_controls(&mut self, job: &Job) -> Answer {
        let h = self.window_for(job.text("app"))?;
        let proc = win::process(h);
        self.refuse_never(job, &proc)?;
        self.listed = self.scan(h, job);
        self.list = job.text("id").to_owned();
        self.window = h;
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

    fn refuse_never(&self, job: &Job, proc: &str) -> Result<(), String> {
        if !job.has("never", proc) {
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
            proc = window.map(win::process).unwrap_or_default();
            if proc.is_empty() {
                return Err(self.l(
                    "Je ne sais pas encore dans quelle fenêtre agir : clique dessus, puis redemande-moi.",
                    "I don't know which window to act in yet: click it, then ask again.",
                ));
            }
            if !job.has("allowed", &proc) {
                return Err(self.l(
                    &format!("« {proc} » n'est pas une appli autorisée : ajoute-la dans Réglages > Contrôle de l'ordinateur."),
                    &format!("“{proc}” isn't an allowed app: add it in Settings > Computer control."),
                ));
            }
        }
        if proc.is_empty() {
            return Err(self.l("Appli refusée.", "App refused."));
        }
        if n > 0 {
            let still = self.list == job.text("list")
                && win::exists(self.window)
                && win::process(self.window) == proc
                && self.listed.get(n - 1).is_some_and(|c| self.same(c));
            if !still {
                return Err(self.changed());
            }
            window = Some(self.window);
        }
        let h = window
            .or_else(|| find_app_window(&proc))
            .ok_or_else(|| self.not_open(&proc))?;
        if let Some(e) = win::blocked(&self.app, h) {
            return Err(e);
        }
        // already in front, or one of its menus is: activating the window would close the menu
        let front = win::foreground();
        if front != h && !popups(h).contains(&front) {
            win::activate(h);
            std::thread::sleep(Duration::from_millis(250));
        }
        // checked again right before the gesture: the window in front must still be the allowed app
        let front = win::foreground();
        if win::process(front) != proc || win::blocked(&self.app, front).is_some() {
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
                if !win::type_text(text, || !job.stopped() && win::foreground() == front) {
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
        h: HWND,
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
        if win::is_password(&c.el) {
            return Err(self.l(
                "Refusé : champ de mot de passe.",
                "Refused: password field.",
            ));
        }
        if job.stopped() {
            return Err(self.stopped());
        }
        if fill {
            let Some((field, false)) = value_of(&c.el) else {
                return Err(self.l(
                    "Ce champ ne peut pas être rempli.",
                    "This field can't be filled.",
                ));
            };
            unsafe { field.SetValue(&windows::core::BSTR::from(text)) }
                .map_err(|e| self.failed(e))?;
            return Ok(self.l(
                &format!("Champ rempli : {shown}."),
                &format!("Field filled: {shown}."),
            ));
        }
        match click(&c.el) {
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
        let focused = unsafe { self.uia.GetFocusedElement() };
        // unknown counts as a password
        if focused.is_ok_and(|el| !win::is_password(&el)) {
            return Ok(());
        }
        Err(self.l(
            "Refusé : Jarvis n'écrit jamais dans un champ de mot de passe.",
            "Refused: Jarvis never types into a password field.",
        ))
    }

    // ---- the Assistant (#251): its draft, in the window captured by Ctrl + click on the sphere ----

    fn type_draft(&self, job: &Job) -> Answer {
        let h = HWND(job.text("hwnd").parse::<isize>().unwrap_or(0) as *mut c_void);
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
        if let Some(e) = win::blocked(&self.app, h) {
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
        if !win::type_draft(job.text("text"), || {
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
        let h = self.window_for(job.text("app"))?;
        self.refuse_never(job, &win::process(h))?;
        if win::foreground() != h {
            win::activate(h);
        }
        std::thread::sleep(Duration::from_millis(250));
        let r = self.guide_steps(job, h);
        ui::close_panel(&self.app, "guide");
        r
    }

    fn guide_steps(&self, job: &Job, h: HWND) -> Answer {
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
        let button = if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 {
            2
        } else {
            1
        };
        let mut look = Instant::now();
        let mut r = RECT::default();
        // a button already held when the step starts does not count
        let (mut was_down, mut inside, mut missing) = (true, false, 0);
        while Instant::now() < until {
            if job.replaced() {
                return Err(self.guide_stopped());
            }
            let down = win::pressed(button);
            if down && !was_down {
                let mut p = POINT::default();
                let _ = unsafe { GetCursorPos(&mut p) };
                inside = p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom;
            }
            if !down && was_down && inside {
                return Ok(());
            }
            was_down = down;
            if !down && Instant::now() >= look {
                look = Instant::now() + Duration::from_millis(400);
                let now = unsafe { c.el.CurrentBoundingRectangle() }.unwrap_or_default();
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

/// The value of a field, and whether it is read-only.
fn value_of(el: &IUIAutomationElement) -> Option<(IUIAutomationValuePattern, bool)> {
    unsafe {
        let p: IUIAutomationValuePattern = el.GetCurrentPatternAs(UIA_ValuePatternId).ok()?;
        let read_only = p.CurrentIsReadOnly().map_or(true, |b| b.as_bool());
        Some((p, read_only))
    }
}

/// None when the element offers no way to be clicked.
fn click(el: &IUIAutomationElement) -> Option<windows::core::Result<()>> {
    unsafe {
        if let Ok(p) = el.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) {
            return Some(p.Invoke());
        }
        if let Ok(p) = el.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId) {
            return Some(p.Toggle());
        }
        if let Ok(p) =
            el.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)
        {
            return Some(p.Select());
        }
        let p = el
            .GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(UIA_ExpandCollapsePatternId);
        p.ok().map(|p| p.Expand())
    }
}

/// The closed list of keys (the names of jarvis-core's `KEYS`).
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
    jarvis_core::local_tools::KEYS
        .contains(&name)
        .then_some(combo)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_allowed_key_exists_and_no_other() {
        for k in jarvis_core::local_tools::KEYS {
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
