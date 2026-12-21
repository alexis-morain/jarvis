// Jarvis's shortcuts, from any window: hold to talk or dictate, double press for hands-free (#347, #349).
// A low-level hook sees every key and only queues it; `Machine` decides, on its own thread, what the keys mean.
// The shortcuts come from raccourcis.json, read again when it changes.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{sync_channel, RecvTimeoutError, SyncSender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use jarvis_core::{shortcuts, turns};
use serde_json::{json, Value};
use tauri::{AppHandle, Manager};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::{caret, ui, win};

const CTRL: u32 = 0x11;
const ALT: u32 = 0x12;
const SHIFT: u32 = 0x10;
const WIN: u32 = 0x5B;
const WIN_RIGHT: u32 = 0x5C;
const HOLD: Duration = Duration::from_millis(250);
const DOUBLE: Duration = Duration::from_millis(450);

static CONTINUOUS: AtomicBool = AtomicBool::new(false);
static HOLDING: AtomicBool = AtomicBool::new(false);
static PAUSED: Mutex<Option<Instant>> = Mutex::new(None);
/// The window dictated text goes to.
static TARGET: Mutex<Option<isize>> = Mutex::new(None);
static KEYS: OnceLock<SyncSender<(u32, bool)>> = OnceLock::new();
/// (key, modifiers) of the shortcuts with a letter, Space or an F key: kept from the app in front.
static SWALLOW: Mutex<Vec<(u32, u8)>> = Mutex::new(Vec::new());
static SWALLOWED: AtomicU32 = AtomicU32::new(0);

/// Text is being dictated into an app: the sphere shows it even when Jarvis is open.
pub fn dictating() -> bool {
    CONTINUOUS.load(Ordering::Relaxed)
        || (HOLDING.load(Ordering::Relaxed) && TARGET.lock().unwrap().is_some())
}

fn paused() -> bool {
    PAUSED
        .lock()
        .unwrap()
        .is_some_and(|until| Instant::now() < until)
}

// ---- one shortcut ----

#[derive(Clone, Debug, PartialEq)]
struct Shortcut {
    keys: BTreeSet<u32>,
    /// The key pressed twice of a double press ("Ctrl+Win+Win"), or the last one.
    trigger: u32,
    double: bool,
}

fn mod_bit(vk: u32) -> u8 {
    match vk {
        CTRL => 1,
        ALT => 2,
        SHIFT => 4,
        WIN => 8,
        _ => 0,
    }
}

/// Left and right keys are the same key.
fn norm(vk: u32) -> u32 {
    match vk {
        0xA2 | 0xA3 => CTRL,
        0xA0 | 0xA1 => SHIFT,
        0xA4 | 0xA5 => ALT,
        WIN_RIGHT => WIN,
        _ => vk,
    }
}

impl Shortcut {
    /// "Ctrl+Win", "Ctrl+Win+Win" (double press), "F9". None when empty (turned off).
    fn parse(s: &str) -> Option<Self> {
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
    fn swallowed(&self) -> Option<(u32, u8)> {
        let key = self.keys.iter().find(|k| mod_bit(**k) == 0)?;
        Some((*key, self.keys.iter().map(|k| mod_bit(*k)).sum()))
    }
}

// ---- what the keys mean ----

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Talk,
    Dialog,
    Assistant,
    HandsFree,
    DialogFree,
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
    /// Another key was pressed with these: a Windows or app shortcut, not Jarvis.
    used: bool,
    last_tap: Option<Instant>,
}

impl Machine {
    fn new(cfg: &Value) -> Self {
        let all = [
            (Talk, "talk"),
            (Dialog, "dialog"),
            (Assistant, "assistant"),
            (HandsFree, "handsfree"),
            (DialogFree, "dialogfree"),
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
        if matches!(kind, Talk | Dialog | Assistant) {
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
            let free = same(HandsFree).or_else(|| same(DialogFree));
            if free.is_some() || matches!(pressed, Some(Talk | Dialog)) {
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
static TOUCHED: AtomicBool = AtomicBool::new(false);

unsafe extern "system" fn mouse_hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    // Jarvis's own gestures are marked as injected by Windows
    if code >= 0 && unsafe { &*(l.0 as *const MSLLHOOKSTRUCT) }.flags & LLMHF_INJECTED == 0 {
        TOUCHED.store(true, Ordering::SeqCst);
    }
    unsafe { CallNextHookEx(None, code, w, l) }
}

fn mission(app: &AppHandle, on: bool) {
    if MISSION.swap(on, Ordering::SeqCst) == on || !on {
        return;
    }
    TOUCHED.store(false, Ordering::SeqCst);
    let app = app.clone();
    // the mouse is only watched during a mission
    std::thread::spawn(move || {
        let hook = unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), None, 0) };
        if let Err(e) = &hook {
            ui::log(&app, &format!("Mission (souris) : {e}"));
        }
        while MISSION.load(Ordering::SeqCst) && !TOUCHED.load(Ordering::SeqCst) {
            let mut msg = MSG::default();
            unsafe {
                MsgWaitForMultipleObjects(None, false, 50, QS_ALLINPUT);
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {}
            }
        }
        if let Ok(h) = hook {
            let _ = unsafe { UnhookWindowsHookEx(h) };
        }
        if TOUCHED.load(Ordering::SeqCst) {
            stop_mission(&app, "souris");
        }
    });
}

fn stop_mission(app: &AppHandle, source: &str) {
    if MISSION.swap(false, Ordering::SeqCst) {
        ui::log(app, &format!("Mission arrêtée ({source})"));
        jarvis_core::local_tools::stop(&app.state::<ui::Host>().data, source);
    }
}

// ---- threads ----

unsafe extern "system" fn hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code >= 0 {
        let k = unsafe { &*(l.0 as *const KBDLLHOOKSTRUCT) };
        if k.dwExtraInfo != win::MARKER {
            let down = matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            if let Some(tx) = KEYS.get() {
                let _ = tx.try_send((norm(k.vkCode), down));
            }
            if swallow(k.vkCode, down) {
                return LRESULT(1);
            }
        }
    }
    unsafe { CallNextHookEx(None, code, w, l) }
}

/// The letter, Space or F key of a shortcut must not also reach the app in front. Runs on every key: kept short.
fn swallow(vk: u32, down: bool) -> bool {
    let current = SWALLOWED.load(Ordering::Relaxed);
    if !down {
        if current == vk {
            SWALLOWED.store(0, Ordering::Relaxed);
        }
        return current == vk;
    }
    if current == vk {
        return true;
    }
    if mod_bit(norm(vk)) != 0 || paused() {
        return false;
    }
    // never wait here: Windows drops a slow hook
    let Ok(list) = SWALLOW.try_lock() else {
        return false;
    };
    if !list.iter().any(|(k, _)| *k == vk) {
        return false;
    }
    let bit = |vk: u32, bit: u8| if win::pressed(vk) { bit } else { 0 };
    let mods = bit(CTRL, 1) | bit(ALT, 2) | bit(SHIFT, 4) | bit(WIN, 8) | bit(WIN_RIGHT, 8);
    let hit = list.contains(&(vk, mods));
    if hit {
        SWALLOWED.store(vk, Ordering::Relaxed);
    }
    hit
}

pub fn start(app: &AppHandle, data: PathBuf) {
    let (tx, rx) = sync_channel(1024);
    let _ = KEYS.set(tx);
    let log = app.clone();
    std::thread::spawn(move || unsafe {
        let install = || SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), None, 0);
        let mut current = install();
        if let Err(e) = &current {
            ui::log(&log, &format!("Raccourcis indisponibles : {e}"));
        }
        // Windows silently drops the hook (sleep, lock screen, slow PC): it is put back every minute
        SetTimer(None, 0, 60_000, None);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == WM_TIMER {
                if let Ok(fresh) = install() {
                    if let Ok(old) = std::mem::replace(&mut current, Ok(fresh)) {
                        let _ = UnhookWindowsHookEx(old);
                    }
                }
            }
        }
    });

    let app = app.clone();
    std::thread::spawn(move || {
        let file = data.join(shortcuts::FILE);
        let stamp = || std::fs::metadata(&file).and_then(|m| m.modified()).ok();
        let load = || {
            let m = Machine::new(&shortcuts::read(&data));
            *SWALLOW.lock().unwrap() = m.all.iter().filter_map(|(_, s)| s.swallowed()).collect();
            m
        };
        let mut read_at = stamp();
        let mut m = load();
        let mut checked = Instant::now();
        let mut last_key = Instant::now();
        let mut escape: Option<Instant> = None;
        loop {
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
                    match m.down.iter().copied().find(|k| !really_down(*k)) {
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

fn really_down(vk: u32) -> bool {
    // Windows never saw a swallowed key go down
    vk == SWALLOWED.load(Ordering::Relaxed)
        || win::pressed(vk)
        || (vk == WIN && win::pressed(WIN_RIGHT))
}

// ---- what Jarvis does ----

enum Place {
    /// An app, or the Assistant's window: the text is typed there.
    App(HWND),
    /// Jarvis's own page writes in its focused field.
    Page,
    Nowhere,
}

fn place(app: &AppHandle) -> Place {
    let fg = win::foreground();
    let is = |label: &str| {
        app.get_webview_window(label)
            .and_then(|w| w.hwnd().ok())
            .is_some_and(|h| h == fg)
    };
    if is("main") {
        Place::Page
    } else if is("assistant") {
        Place::App(fg)
    } else {
        win::app_window(fg).map_or(Place::Nowhere, Place::App)
    }
}

fn aim(h: Option<HWND>) {
    *TARGET.lock().unwrap() = h.map(|h| h.0 as isize);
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
        }
        Fx::StopContinuous => {
            set_continuous(false);
            caret::release();
        }
        Fx::EndHold => {
            HOLDING.store(false, Ordering::Relaxed);
            caret::release();
            turns::broadcast("ptt-stop");
        }
        Fx::Free(DialogFree) => {
            turns::broadcast("handsfree-on");
            ui::show_main(app);
        }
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
                (Assistant, _) => {
                    turns::broadcast("assistant-start");
                    // the window is captured before Jarvis comes to the front
                    let shot = win::screenshot(app, "assistant", win::target());
                    ui::show_main(app);
                    let app = app.clone();
                    std::thread::spawn(move || post(&app, "/api/screen/result", &shot));
                }
                (Talk, Place::App(h)) => {
                    aim(Some(h));
                    turns::broadcast("dictate-start");
                    caret::begin(app, false);
                }
                (Talk, Place::Page) => {
                    turns::broadcast("dictate-field");
                    turns::broadcast("dictate-start");
                }
                // talking to Jarvis; also when there is nowhere to write (desktop, taskbar)
                _ => {
                    turns::broadcast("ptt-start");
                    ui::show_main(app);
                }
            }
        }
    }
}

/// Posts to Jarvis's own server and waits; a failure is written in jarvis.log. Never on the main thread.
pub fn post(app: &AppHandle, path: &str, body: &Value) {
    let url = format!("http://127.0.0.1:{}{path}", ui::port(app));
    let sent = tauri::async_runtime::block_on(
        reqwest::Client::new()
            .post(url)
            .timeout(Duration::from_secs(30))
            .json(body)
            .send(),
    )
    .and_then(|r| r.error_for_status());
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
                type_dictation(&text, more);
                if !error.is_empty() {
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
                let shot = win::screenshot(&app, &id, win::target());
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

/// `more`: continuous dictation goes on, into whichever window is in front now.
fn type_dictation(text: &str, more: bool) {
    let target = {
        let mut t = TARGET.lock().unwrap();
        if more {
            if let Some(h) = win::app_window(win::foreground()) {
                *t = Some(h.0 as isize);
            }
            *t
        } else {
            t.take()
        }
    };
    let Some(h) = target
        .map(|h| HWND(h as *mut _))
        .filter(|h| win::exists(*h))
    else {
        return;
    };
    if text.is_empty() {
        return;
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
            return;
        }
    }
    win::type_text(text, || win::foreground() == h);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn machine() -> (Machine, Instant) {
        (Machine::new(&shortcuts::defaults()), Instant::now())
    }
    const MS: Duration = Duration::from_millis(1);

    #[test]
    fn reads_shortcuts() {
        let s = Shortcut::parse("Ctrl+Win+Win").unwrap();
        assert!(s.double && s.trigger == WIN && s.keys.len() == 2);
        assert_eq!(Shortcut::parse("F9").unwrap().trigger, 0x78);
        let space = Shortcut::parse("Ctrl+Space").unwrap();
        assert_eq!(space.swallowed(), Some((0x20, 1)));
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
