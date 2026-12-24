// Nemos's shortcuts, from any window: hold to talk or dictate, double press for hands-free (#347, #349).
// `keys` (hook.rs on Windows, grab.rs elsewhere) queues the keys; `Machine` decides, on its own thread, what they mean.
// The shortcuts come from raccourcis.json, read again when it changes.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{sync_channel, RecvTimeoutError};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use nemos_core::{shortcuts, turns};
use serde_json::{json, Value};
use tauri::{AppHandle, Manager};

use crate::win::{self, Win};
use crate::{caret, keys, screen, ui};

pub const CTRL: u32 = 0x11;
pub const ALT: u32 = 0x12;
pub const SHIFT: u32 = 0x10;
pub const WIN: u32 = 0x5B;
pub const WIN_RIGHT: u32 = 0x5C;
const HOLD: Duration = Duration::from_millis(250);
const DOUBLE: Duration = Duration::from_millis(450);

static CONTINUOUS: AtomicBool = AtomicBool::new(false);
static HOLDING: AtomicBool = AtomicBool::new(false);
static PAUSED: Mutex<Option<Instant>> = Mutex::new(None);
/// The window dictated text goes to.
static TARGET: Mutex<Option<isize>> = Mutex::new(None);
/// Text is being dictated into an app: the sphere shows it even when Nemos is open.
pub fn dictating() -> bool {
    CONTINUOUS.load(Ordering::Relaxed)
        || (HOLDING.load(Ordering::Relaxed) && TARGET.lock().unwrap().is_some())
}

pub fn paused() -> bool {
    PAUSED
        .lock()
        .unwrap()
        .is_some_and(|until| Instant::now() < until)
}

// ---- one shortcut ----

#[derive(Clone, Debug, PartialEq)]
pub struct Shortcut {
    pub keys: BTreeSet<u32>,
    /// The key pressed twice of a double press ("Ctrl+Win+Win"), or the last one.
    trigger: u32,
    double: bool,
}

pub fn mod_bit(vk: u32) -> u8 {
    match vk {
        CTRL => 1,
        ALT => 2,
        SHIFT => 4,
        WIN => 8,
        _ => 0,
    }
}

impl Shortcut {
    /// "Ctrl+Win", "Ctrl+Win+Win" (double press), "F9". None when empty (turned off).
    pub fn parse(s: &str) -> Option<Self> {
        let mut sc = Self {
            keys: BTreeSet::new(),
            trigger: 0,
            double: false,
        };
        for t in s.split('+') {
            let vk = match t {
                "Ctrl" => CTRL,
                "Alt" => ALT,
                "Shift" => SHIFT,
                "Win" => WIN,
                "Space" => 0x20,
                _ if t.len() == 1 => t
                    .bytes()
                    .next()
                    .filter(u8::is_ascii_alphanumeric)?
                    .to_ascii_uppercase()
                    .into(),
                _ => {
                    let n = t.strip_prefix('F')?.parse::<u32>().ok()?;
                    0x6F + Some(n).filter(|n| (1..=24).contains(n))?
                }
            };
            sc.double |= !sc.keys.insert(vk);
            sc.trigger = vk;
        }
        Some(sc)
    }
    /// Windows or Alt released alone opens the Start menu or a menu bar.
    fn masks(&self) -> bool {
        self.keys.contains(&WIN) || self.keys.contains(&ALT)
    }
}

// ---- what the keys mean ----

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Talk,
    Dialog,
    HandsFree,
    DialogFree,
    /// The text selected in the app in front goes to the Assistant (#739).
    Selection,
}
use Kind::*;

#[derive(Debug, PartialEq)]
enum Fx {
    /// Hides the Start menu.
    Mask,
    Hold(Kind),
    EndHold,
    /// A short press of the dictation or talking keys: it stops hands-free listening.
    Tap,
    Free(Kind),
    StopContinuous,
}

struct Machine {
    /// Hold shortcuts first.
    all: Vec<(Kind, Shortcut)>,
    down: BTreeSet<u32>,
    combo: Option<Kind>,
    armed: Option<(Kind, Instant)>,
    holding: bool,
    /// Another key was pressed with these: a Windows or app shortcut, not Nemos.
    used: bool,
    last_tap: Option<Instant>,
}

impl Machine {
    fn new(cfg: &Value) -> Self {
        let all = [
            (Talk, "talk"),
            (Dialog, "dialog"),
            (HandsFree, "handsfree"),
            (DialogFree, "dialogfree"),
            (Selection, "selection"),
        ]
        .into_iter()
        .filter_map(|(k, f)| Some((k, Shortcut::parse(cfg.get(f)?.as_str()?)?)))
        .collect();
        Self {
            all,
            down: BTreeSet::new(),
            combo: None,
            armed: None,
            holding: false,
            used: false,
            last_tap: None,
        }
    }

    fn get(&self, kind: Kind) -> Option<&Shortcut> {
        self.all.iter().find(|(k, _)| *k == kind).map(|(_, s)| s)
    }

    fn press(&mut self, vk: u32, now: Instant, paused: bool, continuous: bool) -> Vec<Fx> {
        let mut fx = Vec::new();
        if !self.down.insert(vk) {
            return fx; // auto-repeat
        }
        if paused {
            self.used = true;
            self.armed = None;
            if self.down.contains(&WIN) {
                fx.push(Fx::Mask);
            }
            return fx;
        }
        // any key added ends a hold: the user went on to a Windows shortcut (Ctrl+Win+→…)
        if std::mem::take(&mut self.holding) {
            fx.push(Fx::EndHold);
        }
        self.armed = None;
        let matching: Vec<Kind> = self
            .all
            .iter()
            .filter(|(_, s)| s.keys == self.down)
            .map(|(k, _)| *k)
            .collect();
        self.combo = matching.first().copied();
        let Some(kind) = self.combo else {
            if !self.all.iter().any(|(_, s)| s.keys.is_superset(&self.down)) {
                self.used = true;
                self.last_tap = None;
            }
            return fx;
        };
        self.used = false;
        if self.get(kind).is_some_and(Shortcut::masks) {
            fx.push(Fx::Mask);
        }
        // this press ends continuous dictation: it is neither a hold nor a tap
        if continuous && matching.iter().any(|k| matches!(k, Talk | HandsFree)) {
            self.used = true;
            fx.push(Fx::StopContinuous);
            return fx;
        }
        if matches!(kind, Talk | Dialog) {
            self.armed = Some((kind, now));
        }
        fx
    }

    fn release(&mut self, vk: u32, now: Instant, paused: bool) -> Vec<Fx> {
        let mut fx = Vec::new();
        if !self.down.remove(&vk) {
            return fx;
        }
        let pressed = self.combo.take();
        self.armed = None;
        let was_hold = std::mem::take(&mut self.holding);
        if was_hold {
            fx.push(Fx::EndHold);
        }
        let last = self.last_tap.take();
        let keys = pressed
            .filter(|_| !paused && !self.used && !was_hold)
            .and_then(|k| self.get(k))
            .map(|s| s.keys.clone());
        if let Some(keys) = keys {
            let same = |k: Kind| Some((k, self.get(k).filter(|s| s.keys == keys)?.clone()));
            let free = same(HandsFree)
                .or_else(|| same(DialogFree))
                .or_else(|| same(Selection));
            // a request about a text says nothing to hands-free listening
            let listens = free.as_ref().is_some_and(|(k, _)| *k != Selection);
            if listens || matches!(pressed, Some(Talk | Dialog)) {
                fx.push(Fx::Tap);
            }
            match free {
                Some((k, s)) if !s.double => fx.push(Fx::Free(k)),
                Some((k, s)) if vk == s.trigger => {
                    if last.is_some_and(|t| now - t < DOUBLE) {
                        fx.push(Fx::Free(k));
                    } else {
                        self.last_tap = Some(now);
                    }
                }
                _ => {}
            }
        }
        if self.down.is_empty() {
            self.used = false;
        }
        fx
    }

    /// Held long enough: the hold begins.
    fn tick(&mut self, now: Instant) -> Vec<Fx> {
        match self.armed {
            Some((kind, at)) if now - at >= HOLD => {
                self.armed = None;
                self.holding = true;
                vec![Fx::Hold(kind)]
            }
            _ => Vec::new(),
        }
    }
}

// ---- a mission (#529): it stops as soon as the user touches the mouse, or presses Escape twice ----

static MISSION: AtomicBool = AtomicBool::new(false);

fn mission(app: &AppHandle, on: bool) {
    if MISSION.swap(on, Ordering::SeqCst) == on || !on {
        return;
    }
    let app = app.clone();
    // the mouse is only watched during a mission
    std::thread::spawn(move || {
        let source = keys::wait_touch(&app, || MISSION.load(Ordering::SeqCst));
        if let Some(source) = source {
            stop_mission(&app, source);
        }
    });
}

fn stop_mission(app: &AppHandle, source: &str) {
    if MISSION.swap(false, Ordering::SeqCst) {
        ui::log(app, &format!("Mission arrêtée ({source})"));
        nemos_core::local_tools::stop(&app.state::<ui::Host>().data, source);
    }
}

// ---- threads ----

pub fn start(app: &AppHandle, data: PathBuf) {
    let (tx, rx) = sync_channel(1024);
    keys::start(app, tx);

    let app = app.clone();
    std::thread::spawn(move || {
        let file = data.join(shortcuts::FILE);
        let stamp = || std::fs::metadata(&file).and_then(|m| m.modified()).ok();
        let load = || {
            let m = Machine::new(&shortcuts::read(&data));
            keys::take(&app, m.all.iter().map(|(_, s)| s.clone()).collect());
            m
        };
        let mut read_at = stamp();
        let mut m = load();
        let mut checked = Instant::now();
        let mut last_key = Instant::now();
        let mut escape: Option<Instant> = None;
        loop {
            keys::pause(&app, paused());
            let mut fx = match rx.recv_timeout(Duration::from_millis(25)) {
                Ok((vk, down)) => {
                    last_key = Instant::now();
                    if down && vk == 0x1B && MISSION.load(Ordering::SeqCst) {
                        match escape.replace(last_key) {
                            Some(t) if last_key - t < Duration::from_millis(600) => {
                                stop_mission(&app, "echap")
                            }
                            _ => {}
                        }
                    }
                    if down {
                        m.press(vk, last_key, paused(), CONTINUOUS.load(Ordering::Relaxed))
                    } else {
                        m.release(vk, last_key, paused())
                    }
                }
                Err(RecvTimeoutError::Disconnected) => return,
                // a key-up can be lost (Win+L, an administrator's window): read the real state of the keys
                Err(RecvTimeoutError::Timeout)
                    if last_key.elapsed() > Duration::from_millis(300) =>
                {
                    match m.down.iter().copied().find(|k| !keys::really_down(*k)) {
                        Some(k) => m.release(k, Instant::now(), paused()),
                        None => Vec::new(),
                    }
                }
                Err(RecvTimeoutError::Timeout) => Vec::new(),
            };
            fx.extend(m.tick(Instant::now()));
            for f in fx {
                run(&app, f);
            }
            if checked.elapsed() > Duration::from_secs(1) {
                checked = Instant::now();
                if stamp() != read_at && m.down.is_empty() {
                    read_at = stamp();
                    m = load();
                }
            }
        }
    });
}

// ---- what Nemos does ----

enum Place {
    /// An app, or the Assistant's window: the text is typed there.
    App(Win),
    /// Nemos's own page writes in its focused field.
    Page,
    Nowhere,
}

fn place(app: &AppHandle) -> Place {
    let is = |label: &str| {
        app.get_webview_window(label)
            .is_some_and(|w| win::is_front(&w))
    };
    let fg = win::foreground();
    if is("main") {
        Place::Page
    } else if is("assistant") {
        Place::App(fg)
    } else {
        win::app_window(fg).map_or(Place::Nowhere, Place::App)
    }
}

fn aim(h: Option<Win>) {
    *TARGET.lock().unwrap() = h.map(win::id);
}

fn set_continuous(on: bool) {
    if CONTINUOUS.swap(on, Ordering::Relaxed) != on {
        turns::broadcast(if on {
            "continuous-dictation-on"
        } else {
            "continuous-dictation-off"
        });
    }
}

fn run(app: &AppHandle, fx: Fx) {
    match fx {
        Fx::Mask => win::mask_key(),
        Fx::Tap => {
            turns::broadcast("ctrlwin-tap");
            ui::tell_voice(app, "tap");
        }
        Fx::StopContinuous => {
            set_continuous(false);
            caret::release();
        }
        Fx::EndHold => {
            HOLDING.store(false, Ordering::Relaxed);
            caret::release();
            turns::broadcast("ptt-stop");
            ui::tell_voice(app, "release");
        }
        Fx::Free(DialogFree) if ui::reduced(app) => ui::tell_voice(app, "handsfree"),
        Fx::Free(DialogFree) => {
            turns::broadcast("handsfree-on");
            ui::show_main(app);
        }
        Fx::Free(Selection) => screen::grab_selection(app),
        Fx::Free(_) => match place(app) {
            Place::App(h) => {
                aim(Some(h));
                set_continuous(true);
                caret::begin(app, true);
            }
            Place::Page => {
                turns::broadcast("dictate-field");
                set_continuous(true);
            }
            Place::Nowhere => {}
        },
        Fx::Hold(kind) => {
            HOLDING.store(true, Ordering::Relaxed);
            aim(None);
            match (kind, place(app)) {
                (Talk, Place::App(h)) => {
                    aim(Some(h));
                    // the sphere lets go of the microphone
                    ui::tell_voice(app, "stop");
                    turns::broadcast("dictate-start");
                    caret::begin(app, false);
                }
                (Talk, Place::Page) => {
                    turns::broadcast("dictate-field");
                    turns::broadcast("dictate-start");
                }
                // talking to Nemos; also when there is nowhere to write (desktop, taskbar)
                _ if ui::reduced(app) => ui::tell_voice(app, "ptt"),
                _ => {
                    turns::broadcast("ptt-start");
                    ui::show_main(app);
                }
            }
        }
    }
}

/// The request is made inside the runtime: its time limit needs one, and panics on a plain thread (#726).
fn local_post(url: &str, body: &Value) -> reqwest::Result<reqwest::Response> {
    tauri::async_runtime::block_on(async {
        reqwest::Client::new()
            .post(url)
            .timeout(Duration::from_secs(30))
            .json(body)
            .send()
            .await?
            .error_for_status()
    })
}

/// Posts to Nemos's own server and waits; a failure is written in nemos.log. Never on the main thread.
pub fn post(app: &AppHandle, path: &str, body: &Value) {
    let url = format!("http://127.0.0.1:{}{path}", ui::port(app));
    let sent = local_post(&url, body);
    if let Err(e) = sent {
        ui::log(app, &format!("Envoi au moteur impossible ({path}) : {e}"));
    }
}

/// The server's commands about dictation, the shortcuts, the screen and the other windows.
pub fn command(app: &AppHandle, cmd: &str, msg: &Value) {
    let on = msg.get("on") == Some(&json!(true));
    match cmd {
        // recorded in the settings: the keys must reach the page. Never longer than 30 s, if the page is gone.
        "shortcuts-pause" => {
            *PAUSED.lock().unwrap() = on.then(|| Instant::now() + Duration::from_secs(30))
        }
        // the page stopped by itself (reload, engine error)
        "dictation-state" => {
            CONTINUOUS.store(on, Ordering::Relaxed);
            if !on {
                caret::release();
            }
        }
        "level" => caret::level(msg.get("level").and_then(Value::as_f64).unwrap_or(0.0)),
        "caret-click" => caret::clicked(app),
        #[cfg(not(target_os = "linux"))]
        "speech-start" | "speech-stop" => crate::speech::command(cmd, msg),
        "act-mission" => mission(app, on),
        "type" => {
            let text = msg.get("text").and_then(Value::as_str).unwrap_or("");
            let (text, more) = (text.to_owned(), msg.get("more") == Some(&json!(true)));
            let error = msg.get("error").and_then(Value::as_str).unwrap_or("");
            let (error, app) = (error.to_owned(), app.clone());
            // one after the other: two phrases must not mix their letters
            static TYPING: Mutex<()> = Mutex::new(());
            std::thread::spawn(move || {
                let _one = TYPING.lock();
                let typed = type_dictation(&app, &text, more);
                if !typed {
                    caret::fail(&app, "paste");
                } else if !error.is_empty() {
                    caret::fail(&app, &error);
                } else if !more {
                    caret::done();
                }
            });
        }
        "screen" => {
            let id = msg
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let app = app.clone();
            std::thread::spawn(move || {
                let shot = screen::screenshot(&app, &id, win::target());
                post(&app, "/api/screen/result", &shot);
            });
        }
        "focus-back" => crate::focus::back(app),
        "focus-snooze" => crate::focus::snooze(app),
        _ if cmd.starts_with("act-") => {
            if cmd == "act-stop" {
                MISSION.store(false, Ordering::SeqCst);
            }
            crate::actions::handle(app, cmd, msg)
        }
        _ => {}
    }
}

/// `more`: continuous dictation goes on, into whichever window is in front now. False when the text could only be copied.
fn type_dictation(app: &AppHandle, text: &str, more: bool) -> bool {
    let target = {
        let mut t = TARGET.lock().unwrap();
        if more {
            if let Some(h) = win::app_window(win::foreground()) {
                *t = Some(win::id(h));
            }
            *t
        } else {
            t.take()
        }
    };
    let Some(h) = target.map(win::from_id).filter(|h| win::exists(*h)) else {
        return true;
    };
    if text.is_empty() {
        return true;
    }
    // the system does not let Nemos type: the text is not lost, the user pastes it
    if win::prepare(true).is_err() {
        win::copy(app, text);
        return false;
    }
    // with a modifier still held, the text would turn into Ctrl + letter shortcuts
    for _ in 0..60 {
        if ![CTRL, SHIFT, ALT, WIN, WIN_RIGHT]
            .into_iter()
            .any(win::pressed)
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    if win::foreground() != h {
        win::activate(h);
        std::thread::sleep(Duration::from_millis(120));
        // never type into another window than the one dictated to
        if win::foreground() != h {
            return true;
        }
    }
    win::type_text(app, text, || win::foreground() == h);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn machine() -> (Machine, Instant) {
        // the defaults of Windows: the other systems have their own
        let cfg = json!({ "talk": "Ctrl+Win", "handsfree": "Ctrl+Win+Win" });
        (Machine::new(&cfg), Instant::now())
    }
    const MS: Duration = Duration::from_millis(1);

    #[test]
    fn a_post_from_a_plain_thread_fails_without_a_panic() {
        // nothing listens on port 9: an error is expected, not the loss of the thread
        let sent = std::thread::spawn(|| local_post("http://127.0.0.1:9/x", &json!({})).is_err());
        assert!(sent.join().unwrap());
    }

    #[test]
    fn reads_shortcuts() {
        let s = Shortcut::parse("Ctrl+Win+Win").unwrap();
        assert!(s.double && s.trigger == WIN && s.keys.len() == 2);
        assert_eq!(Shortcut::parse("F9").unwrap().trigger, 0x78);
        assert_eq!(Shortcut::parse(""), None);
    }

    #[test]
    fn holding_dictates_until_the_keys_are_released() {
        let (mut m, t) = machine();
        assert!(m.press(CTRL, t, false, false).is_empty());
        assert_eq!(m.press(WIN, t, false, false), [Fx::Mask]);
        assert!(m.tick(t + 100 * MS).is_empty());
        assert_eq!(m.tick(t + 260 * MS), [Fx::Hold(Talk)]);
        assert_eq!(m.release(WIN, t + 900 * MS, false), [Fx::EndHold]);
        assert!(m.release(CTRL, t + 910 * MS, false).is_empty());
    }

    #[test]
    fn a_double_press_starts_continuous_dictation_and_the_next_one_stops_it() {
        let (mut m, t) = machine();
        m.press(CTRL, t, false, false);
        m.press(WIN, t, false, false);
        assert_eq!(m.release(WIN, t + 50 * MS, false), [Fx::Tap]);
        m.press(WIN, t + 150 * MS, false, false);
        assert_eq!(
            m.release(WIN, t + 200 * MS, false),
            [Fx::Tap, Fx::Free(HandsFree)]
        );
        m.release(CTRL, t + 250 * MS, false);
        m.press(CTRL, t + 5000 * MS, false, true);
        assert_eq!(
            m.press(WIN, t + 5000 * MS, false, true),
            [Fx::Mask, Fx::StopContinuous]
        );
        assert!(m.tick(t + 6000 * MS).is_empty());
    }

    #[test]
    fn a_shortcut_with_a_key_works_like_the_others() {
        // the keys as grab.rs sends them: all of them again at each press, the last one alone at each release
        let cfg = json!({ "talk": "Ctrl+Shift+Space", "handsfree": "Ctrl+Shift+Space+Space", "dialog": "Ctrl+Space" });
        let (mut m, t) = (Machine::new(&cfg), Instant::now());
        for at in [0, 150] {
            for k in [SHIFT, CTRL, 0x20] {
                assert!(m.press(k, t + at * MS, false, false).is_empty());
            }
            let fx = m.release(0x20, t + (at + 50) * MS, false);
            assert_eq!(fx.contains(&Fx::Free(HandsFree)), at == 150);
        }
        m.press(0x20, t + 2000 * MS, false, false);
        assert_eq!(m.tick(t + 2300 * MS), [Fx::Hold(Talk)]);
    }

    #[test]
    fn the_selection_shortcut_acts_once_and_stops_nothing() {
        let cfg = json!({ "talk": "Ctrl+Win", "selection": "Shift+Win+E" });
        let (mut m, t) = (Machine::new(&cfg), Instant::now());
        m.press(SHIFT, t, false, false);
        m.press(WIN, t, false, false);
        assert_eq!(m.press(0x45, t, false, false), [Fx::Mask]);
        assert!(m.tick(t + 900 * MS).is_empty());
        assert_eq!(m.release(0x45, t + 900 * MS, false), [Fx::Free(Selection)]);
        assert!(m.release(WIN, t + 910 * MS, false).is_empty());
        assert!(m.release(SHIFT, t + 920 * MS, false).is_empty());
    }

    #[test]
    fn a_windows_shortcut_is_left_alone() {
        let (mut m, t) = machine();
        m.press(CTRL, t, false, false);
        m.press(WIN, t, false, false);
        m.press(0x27, t + 50 * MS, false, false); // Ctrl + Windows + right arrow
        assert!(m.tick(t + 900 * MS).is_empty());
        assert!(m.release(0x27, t + 900 * MS, false).is_empty());
        assert!(m.release(WIN, t + 910 * MS, false).is_empty());
    }
}
