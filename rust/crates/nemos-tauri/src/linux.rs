// Linux: the windows of the other apps, the keyboard and the clipboard, behind the same functions as win.rs.
// X11 tells everything. Wayland tells an app nothing about the others: their windows and buttons come from the
// accessibility bus (AT-SPI), and the keyboard from the desktop portal, which asks the user first.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::io::Read as _;
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::sync::mpsc::channel;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use gtk::gio::prelude::*;
use gtk::gio::{
    BusType, Cancellable, DBusCallFlags, DBusConnection, DBusConnectionFlags, DBusSignalFlags,
};
use gtk::glib::{MainContext, Variant};
use gtk::{gdk, gio};
use image::RgbImage;
use tauri::AppHandle;
use x11rb::connection::Connection;
use x11rb::protocol::xkb::ConnectionExt as _;
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ClientMessageEvent, ConnectionExt as _, EventMask, GetKeyboardMappingReply,
    ImageFormat, KeyButMask, MapState,
};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;
use xkeysym::Keysym;

#[path = "unix.rs"]
mod unix;
pub use unix::*;

// ---- X11 ----

struct X {
    c: RustConnection,
    root: u32,
}

/// The X server, when the session is X11: under Wayland it only knows a part of the windows.
fn x() -> Option<&'static X> {
    static X11: OnceLock<Option<X>> = OnceLock::new();
    X11.get_or_init(|| {
        if std::env::var_os("WAYLAND_DISPLAY").is_some() {
            return None;
        }
        let (c, screen) = x11rb::connect(None).ok()?;
        c.xkb_use_extension(1, 0).ok()?.reply().ok()?;
        let root = c.setup().roots.get(screen)?.root;
        Some(X { c, root })
    })
    .as_ref()
}

impl X {
    fn atom(&self, name: &str) -> Atom {
        // interned atoms never change: a round trip to the local server is cheap enough
        let reply = self.c.intern_atom(false, name.as_bytes()).ok();
        reply.and_then(|r| r.reply().ok()).map_or(0, |r| r.atom)
    }

    fn bytes(&self, h: u32, name: &str) -> Vec<u8> {
        let kind = AtomEnum::ANY;
        let reply = self
            .c
            .get_property(false, h, self.atom(name), kind, 0, 4096)
            .ok();
        reply
            .and_then(|r| r.reply().ok())
            .map_or(Vec::new(), |r| r.value)
    }

    fn numbers(&self, h: u32, name: &str) -> Vec<u32> {
        let b = self.bytes(h, name);
        b.chunks_exact(4)
            .map(|c| u32::from_ne_bytes([c[0], c[1], c[2], c[3]]))
            .collect()
    }

    fn has(&self, h: u32, name: &str, one_of: &[&str]) -> bool {
        let list = self.numbers(h, name);
        !list.is_empty() && one_of.iter().any(|a| list.contains(&self.atom(a)))
    }

    /// Asks the window manager.
    fn ask(&self, h: u32, name: &str, data: [u32; 5]) {
        let e = ClientMessageEvent::new(32, h, self.atom(name), data);
        let to = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        let _ = self.c.send_event(false, self.root, to, e);
        let _ = self.c.flush();
    }

    fn key(&self, code: u8, down: bool) {
        // KeyPress is 2, KeyRelease 3
        let kind = if down { 2 } else { 3 };
        let _ = self.c.xtest_fake_input(kind, code, 0, self.root, 0, 0, 0);
        let _ = self.c.flush();
    }

    fn keymap(&self) -> Option<Keymap> {
        let s = self.c.setup();
        let count = s.max_keycode - s.min_keycode + 1;
        let map = self.c.get_keyboard_mapping(s.min_keycode, count).ok()?;
        Some(Keymap {
            first: s.min_keycode,
            map: map.reply().ok()?,
        })
    }

    /// Which keys are held, by code.
    fn held(&self) -> Option<[u8; 32]> {
        Some(self.c.query_keymap().ok()?.reply().ok()?.keys)
    }
}

struct Keymap {
    first: u8,
    map: GetKeyboardMappingReply,
}

impl Keymap {
    /// The key and its level (1: Shift, 2: AltGr, 3: both) that give this symbol in the first layout.
    fn find(&self, sym: u32) -> Option<(u8, usize)> {
        let per = usize::from(self.map.keysyms_per_keycode).max(1);
        // columns 2 and 3 belong to the second layout
        for (level, column) in [(0, 0), (1, 1), (2, 4), (3, 5)] {
            if column >= per {
                break;
            }
            let hit = self
                .map
                .keysyms
                .chunks(per)
                .position(|k| k.get(column) == Some(&sym));
            if let Some(i) = hit {
                return Some((self.first + i as u8, level));
            }
        }
        None
    }

    /// The keys of a text, or None when this keyboard cannot type all of it.
    fn text(&self, text: &str, shift_enter: bool) -> Option<Vec<(u8, usize)>> {
        text.chars()
            .filter(|c| *c != '\r')
            .map(|c| match c {
                '\n' => Some((self.find(RETURN)?.0, usize::from(shift_enter))),
                '\t' => self.find(0xff09),
                c => self.find(Keysym::from_char(c).raw()),
            })
            .collect()
    }
}

const RETURN: u32 = 0xff0d;
const SHIFT_L: u32 = 0xffe1;
const LEVEL3: u32 = 0xfe03;

/// The symbols of a key of `Machine` and `key_combo`, which speak in Windows key codes.
fn symbols(vk: u32) -> Vec<u32> {
    match vk {
        0x11 => vec![0xffe3, 0xffe4],
        0x10 => vec![SHIFT_L, 0xffe2],
        0x12 => vec![0xffe9, 0xffea],
        0x5B => vec![0xffeb],
        0x5C => vec![0xffec],
        0x08 => vec![0xff08],
        0x09 => vec![0xff09],
        0x0D => vec![RETURN],
        0x1B => vec![0xff1b],
        0x20 => vec![0x20],
        0x21 => vec![0xff55],
        0x22 => vec![0xff56],
        0x23 => vec![0xff57],
        0x24 => vec![0xff50],
        0x25..=0x28 => vec![0xff51 + vk - 0x25],
        0x70..=0x87 => vec![0xffbe + vk - 0x70],
        0x41..=0x5A => vec![vk + 0x20],
        // the digits are on the second level of a French keyboard
        0x30..=0x39 => vec![vk],
        _ => Vec::new(),
    }
}

// ---- the windows ----

pub fn sees_windows() -> bool {
    x().is_some()
}

pub fn foreground() -> Win {
    let Some(x) = x() else {
        return Win(active_frame().unwrap_or(0));
    };
    let h = x.numbers(x.root, "_NET_ACTIVE_WINDOW");
    Win(h.first().map_or(0, |h| *h as isize))
}

pub fn windows() -> Vec<Win> {
    let Some(x) = x() else {
        return frames().into_iter().map(Win).collect();
    };
    let mut list = x.numbers(x.root, "_NET_CLIENT_LIST_STACKING");
    if list.is_empty() {
        list = x.numbers(x.root, "_NET_CLIENT_LIST");
    }
    // the one on top first
    list.into_iter().rev().map(|h| Win(h as isize)).collect()
}

/// Not the desktop, nor a panel.
pub fn is_app(h: Win) -> bool {
    let bars = ["_NET_WM_WINDOW_TYPE_DESKTOP", "_NET_WM_WINDOW_TYPE_DOCK"];
    x().is_none_or(|x| !x.has(h.0 as u32, "_NET_WM_WINDOW_TYPE", &bars))
}

pub fn exists(h: Win) -> bool {
    if h.0 == 0 {
        return false;
    }
    match x() {
        Some(x) => {
            let a = x.c.get_window_attributes(h.0 as u32).ok();
            a.is_some_and(|a| a.reply().is_ok())
        }
        None => frame(h).is_some_and(|el| states(&el).is_some()),
    }
}

/// Minimised, or not on screen.
pub fn hidden(h: Win) -> bool {
    match x() {
        Some(x) => {
            let a = x.c.get_window_attributes(h.0 as u32).ok();
            a.and_then(|a| a.reply().ok())
                .is_none_or(|a| a.map_state != MapState::VIEWABLE)
                || x.has(h.0 as u32, "_NET_WM_STATE", &["_NET_WM_STATE_HIDDEN"])
        }
        None => frame(h)
            .and_then(|el| states(&el))
            .is_none_or(|s| !on(s, SHOWING)),
    }
}

pub fn title(h: Win) -> String {
    let Some(x) = x() else {
        return frame(h).map(|el| own_name(&el)).unwrap_or_default();
    };
    let mut t = x.bytes(h.0 as u32, "_NET_WM_NAME");
    if t.is_empty() {
        t = x.bytes(h.0 as u32, "WM_NAME");
    }
    String::from_utf8_lossy(&t).into_owned()
}

pub fn pid(h: Win) -> u32 {
    match x() {
        Some(x) => x
            .numbers(h.0 as u32, "_NET_WM_PID")
            .first()
            .copied()
            .unwrap_or(0),
        None => frame(h).map_or(0, |el| bus_pid(&el.bus)),
    }
}

/// The program's name, in lower case; the script's for a program that runs one.
fn program(pid: u32) -> String {
    let stem = |p: &str| {
        let p = std::path::Path::new(p.trim_end_matches(" (deleted)"));
        p.file_stem()
            .map(|s| s.to_string_lossy().to_lowercase())
            .unwrap_or_default()
    };
    let exe = std::fs::read_link(format!("/proc/{pid}/exe"))
        .map(|p| stem(&p.to_string_lossy()))
        .unwrap_or_default();
    let runs = [
        "python", "perl", "java", "node", "gjs", "bash", "dash", "ruby",
    ];
    if runs.iter().any(|r| exe.starts_with(r)) {
        let line = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
        let line = String::from_utf8_lossy(&line).into_owned();
        let script = line.split('\0').skip(1).find(|a| !a.starts_with('-'));
        if let Some(s) = script.map(stem).filter(|s| !s.is_empty()) {
            return s;
        }
    }
    exe
}

/// Every name the settings may know the window's app by: its program, then its class (« google-chrome »).
pub fn names(h: Win) -> Vec<String> {
    if h.0 == 0 {
        return Vec::new();
    }
    let mut out = vec![program(pid(h))];
    if let Some(x) = x() {
        let class = x.bytes(h.0 as u32, "WM_CLASS");
        out.extend(
            String::from_utf8_lossy(&class)
                .split('\0')
                .map(str::to_lowercase),
        );
    }
    out.retain(|n| !n.is_empty());
    out
}

pub fn process(h: Win) -> String {
    names(h).into_iter().next().unwrap_or_default()
}

pub fn activate(h: Win) {
    match x() {
        // 2: asked by the user, through a tool
        Some(x) => x.ask(h.0 as u32, "_NET_ACTIVE_WINDOW", [2, 0, 0, 0, 0]),
        // shortcut: Wayland lets no app raise another's window; most compositors ignore this, and the
        // callers check the window in front afterwards
        None => {
            if let Some(el) = frame(h) {
                call(&el, COMPONENT, "GrabFocus", None);
            }
        }
    }
}

pub fn minimize(h: Win) {
    if let Some(x) = x() {
        x.ask(h.0 as u32, "WM_CHANGE_STATE", [3, 0, 0, 0, 0]);
    }
}

pub fn rect(h: Win) -> Option<RECT> {
    let x = x()?;
    let id = h.0 as u32;
    let g = x.c.get_geometry(id).ok()?.reply().ok()?;
    let at = x.c.translate_coordinates(id, x.root, 0, 0).ok()?;
    let at = at.reply().ok()?;
    let (left, top) = (i32::from(at.dst_x), i32::from(at.dst_y));
    Some(RECT {
        left,
        top,
        right: left + i32::from(g.width),
        bottom: top + i32::from(g.height),
    })
}

pub fn capture(h: Win) -> Option<RgbImage> {
    let x = x()?;
    let (r, id) = (rect(h)?, h.0 as u32);
    let screen = x.c.get_geometry(x.root).ok()?.reply().ok()?;
    // X11 refuses the part of a window that is off the screen
    let (left, top) = (r.left.max(0), r.top.max(0));
    let w = r.right.min(i32::from(screen.width)) - left;
    let t = r.bottom.min(i32::from(screen.height)) - top;
    if w <= 0 || t <= 0 {
        return None;
    }
    let (dx, dy) = ((left - r.left) as i16, (top - r.top) as i16);
    let image =
        x.c.get_image(ImageFormat::Z_PIXMAP, id, dx, dy, w as u16, t as u16, !0)
            .ok()?
            .reply()
            .ok()?;
    // shortcut: 24-bit colours only, the depth of every current screen
    if image.data.len() != (w * t * 4) as usize {
        return None;
    }
    let rgb = image.data.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0]]);
    RgbImage::from_raw(w as u32, t as u32, rgb.collect())
}

// ---- the keyboard and the mouse ----

pub fn mouse() -> (i32, i32) {
    pointer().map_or((0, 0), |(x, y, _)| (x, y))
}

/// The main button of the mouse is held.
pub fn clicking() -> bool {
    pointer().is_some_and(|(_, _, held)| held)
}

fn pointer() -> Option<(i32, i32, bool)> {
    let x = x()?;
    let p = x.c.query_pointer(x.root).ok()?.reply().ok()?;
    Some((
        i32::from(p.root_x),
        i32::from(p.root_y),
        p.mask.contains(KeyButMask::BUTTON1),
    ))
}

pub fn pressed(vk: u32) -> bool {
    // asked many times a second: the layout is read again every few seconds only
    static MAP: Mutex<Option<(Instant, Keymap)>> = Mutex::new(None);
    let Some(x) = x() else { return false };
    let mut map = MAP.lock().unwrap();
    if map
        .as_ref()
        .is_none_or(|(at, _)| at.elapsed() > Duration::from_secs(5))
    {
        *map = x.keymap().map(|m| (Instant::now(), m));
    }
    let (Some((_, map)), Some(held)) = (&*map, x.held()) else {
        return false;
    };
    let down = |code: u8| held[usize::from(code / 8)] & (1 << (code % 8)) != 0;
    let codes = symbols(vk).into_iter().filter_map(|s| map.find(s));
    codes.into_iter().any(|(code, _)| down(code))
}

pub fn press(combo: &[u16]) {
    let syms: Vec<u32> = combo
        .iter()
        .filter_map(|vk| symbols(u32::from(*vk)).first().copied())
        .collect();
    let Some(x) = x() else {
        for (down, list) in [
            (true, syms.clone()),
            (false, syms.into_iter().rev().collect()),
        ] {
            for s in list {
                portal_key(s, down);
            }
        }
        return;
    };
    let Some(map) = x.keymap() else { return };
    let codes: Vec<u8> = syms
        .iter()
        .filter_map(|s| map.find(*s))
        .map(|(c, _)| c)
        .collect();
    for c in &codes {
        x.key(*c, true);
    }
    for c in codes.iter().rev() {
        x.key(*c, false);
    }
}

pub fn release_modifiers() {
    let Some(x) = x() else { return };
    let Some(map) = x.keymap() else { return };
    let mods = [0x10, 0x11, 0x12, 0x5B].into_iter().flat_map(symbols);
    for (code, _) in mods.chain([LEVEL3]).filter_map(|s| map.find(s)) {
        x.key(code, false);
    }
}

/// Simulated keystrokes, or a paste for a text this keyboard cannot type. Stops, and says false, once `go_on` does.
pub fn type_text(app: &AppHandle, text: &str, go_on: impl Fn() -> bool) -> bool {
    type_keys(app, text, false, go_on)
}

/// Same, with Shift + Enter for a line break: a chat app never sends the message, the user does.
pub fn type_draft(app: &AppHandle, text: &str, go_on: impl Fn() -> bool) -> bool {
    type_keys(app, text, true, go_on)
}

fn type_keys(app: &AppHandle, text: &str, shift_enter: bool, go_on: impl Fn() -> bool) -> bool {
    let Some(x) = x() else {
        for c in text.chars().filter(|c| *c != '\r') {
            if !go_on() {
                return false;
            }
            let shift = shift_enter && c == '\n';
            let sym = match c {
                '\n' => RETURN,
                '\t' => 0xff09,
                c => Keysym::from_char(c).raw(),
            };
            if shift {
                portal_key(SHIFT_L, true);
            }
            portal_key(sym, true);
            portal_key(sym, false);
            if shift {
                portal_key(SHIFT_L, false);
            }
        }
        return true;
    };
    let state = x.c.xkb_get_state(0x100).ok().and_then(|s| s.reply().ok());
    // Caps Lock or a second layout would change every letter
    let plain = state.is_some_and(|s| {
        u8::from(s.group) == 0
            && !s
                .locked_mods
                .contains(x11rb::protocol::xproto::ModMask::LOCK)
    });
    let map = x.keymap().filter(|_| plain);
    let keys = map.as_ref().and_then(|m| {
        Some((
            m.text(text, shift_enter)?,
            m.find(SHIFT_L)?.0,
            m.find(LEVEL3),
        ))
    });
    let Some((keys, shift, level3)) = keys else {
        return go_on() && paste(app, x, text);
    };
    for (code, level) in keys {
        if !go_on() {
            return false;
        }
        let mut mods = Vec::new();
        if level & 1 != 0 {
            mods.push(shift);
        }
        if level & 2 != 0 {
            match level3 {
                Some((c, _)) => mods.push(c),
                None => continue,
            }
        }
        for m in &mods {
            x.key(*m, true);
        }
        x.key(code, true);
        x.key(code, false);
        for m in &mods {
            x.key(*m, false);
        }
        std::thread::sleep(Duration::from_millis(3));
    }
    true
}

/// Shift + Insert, which terminals take too. The text that was in the clipboard comes back afterwards.
/// shortcut: a copied picture is lost, keep every format of the clipboard if it ever bothers someone.
fn paste(app: &AppHandle, x: &X, text: &str) -> bool {
    let Some((shift, insert)) = x
        .keymap()
        .and_then(|m| Some((m.find(SHIFT_L)?.0, m.find(0xff63)?.0)))
    else {
        return false;
    };
    let before = clipboard(app);
    copy(app, text);
    x.key(shift, true);
    x.key(insert, true);
    x.key(insert, false);
    x.key(shift, false);
    // the app reads the clipboard in its own time
    std::thread::sleep(Duration::from_millis(500));
    if !before.is_empty() {
        copy(app, &before);
    }
    true
}

// ---- the clipboard: GTK wants its own thread ----

fn on_main<T: Send + 'static>(
    app: &AppHandle,
    f: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (tx, rx) = channel();
    app.run_on_main_thread(move || {
        let _ = tx.send(f());
    })
    .ok()?;
    rx.recv_timeout(Duration::from_secs(3)).ok()
}

/// A message on its own, before any window of Nemos exists. Waits for the user to close it.
pub fn alert(title: &str, text: &str) {
    let tries: [(&str, &[&str]); 3] = [
        (
            "zenity",
            &["--warning", "--no-markup", "--title", title, "--text", text],
        ),
        ("kdialog", &["--title", title, "--sorry", text]),
        ("notify-send", &[title, text]),
    ];
    // the first one installed: its exit code only says how it was closed
    let _ = tries
        .iter()
        .find(|(cmd, args)| std::process::Command::new(cmd).args(*args).status().is_ok());
}

pub fn clipboard(app: &AppHandle) -> String {
    on_main(app, || {
        let c = gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD);
        c.wait_for_text().map(|t| t.to_string())
    })
    .flatten()
    .unwrap_or_default()
}

pub fn copy(app: &AppHandle, text: &str) {
    let text = text.to_owned();
    on_main(app, move || {
        for s in [gdk::SELECTION_CLIPBOARD, gdk::SELECTION_PRIMARY] {
            gtk::Clipboard::get(&s).set_text(&text);
        }
    });
}

// ---- Wayland: the keyboard, through the desktop portal ----

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const REMOTE: &str = "org.freedesktop.portal.RemoteDesktop";

/// The session the user accepted.
static SESSION: Mutex<Option<(DBusConnection, String)>> = Mutex::new(None);

/// Reading asks for nothing. Typing under Wayland opens the system's own question, once per launch.
pub fn prepare(typing: bool) -> Result<(), (&'static str, &'static str)> {
    if !typing || sees_windows() {
        return Ok(());
    }
    let mut session = SESSION.lock().unwrap();
    if session.as_ref().is_none_or(|(c, _)| c.is_closed()) {
        *session = open_session();
    }
    match *session {
        Some(_) => Ok(()),
        None => Err((
            "Sous Wayland, ton bureau doit autoriser Nemos à écrire à ta place : il a refusé, ou ne sait pas le faire. Une session X11 n'a pas cette limite.",
            "On Wayland, your desktop must allow Nemos to type for you: it refused, or can't do it. An X11 session has no such limit.",
        )),
    }
}

fn dict(entries: &[(&str, Variant)]) -> Variant {
    let d = gtk::glib::VariantDict::new(None);
    for (k, v) in entries {
        d.insert_value(k, v);
    }
    d.end()
}

/// One question to the portal: the answer comes later, as a signal, once the user has chosen.
fn ask_portal(
    bus: &DBusConnection,
    method: &str,
    args: &dyn Fn(Variant) -> Variant,
) -> Option<Variant> {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let token = format!("nemos{n}");
    let me = bus.unique_name()?.trim_start_matches(':').replace('.', "_");
    let path = format!("{PORTAL_PATH}/request/{me}/{token}");
    let answer: Rc<RefCell<Option<Variant>>> = Rc::default();
    let seen = answer.clone();
    let _listening = bus.subscribe_to_signal(
        Some(PORTAL),
        Some("org.freedesktop.portal.Request"),
        Some("Response"),
        Some(&path),
        None,
        DBusSignalFlags::NONE,
        move |s| {
            *seen.borrow_mut() = Some(s.parameters.clone());
        },
    );
    bus.call_sync(
        Some(PORTAL),
        PORTAL_PATH,
        REMOTE,
        method,
        Some(&args(token.to_variant())),
        None,
        DBusCallFlags::NONE,
        5000,
        Cancellable::NONE,
    )
    .ok()?;
    let until = Instant::now() + Duration::from_secs(60);
    while Instant::now() < until {
        MainContext::ref_thread_default().iteration(false);
        if let Some(a) = answer.borrow_mut().take() {
            // 0: accepted
            return (a.child_value(0).get::<u32>() == Some(0)).then(|| a.child_value(1));
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    None
}

fn open_session() -> Option<(DBusConnection, String)> {
    let context = MainContext::new();
    context
        .with_thread_default(|| {
            let bus = gio::bus_get_sync(BusType::Session, Cancellable::NONE).ok()?;
            let made = ask_portal(&bus, "CreateSession", &|token| {
                let name = "nemos".to_variant();
                let o = dict(&[("handle_token", token), ("session_handle_token", name)]);
                Variant::tuple_from_iter([o])
            })?;
            let session = gtk::glib::VariantDict::new(Some(&made))
                .lookup::<String>("session_handle")
                .ok()
                .flatten()?;
            let handle = gtk::glib::variant::ObjectPath::try_from(session.clone()).ok()?;
            let handle = handle.to_variant();
            // 1: a keyboard, and nothing else
            ask_portal(&bus, "SelectDevices", &|token| {
                let o = dict(&[("handle_token", token), ("types", 1u32.to_variant())]);
                Variant::tuple_from_iter([handle.clone(), o])
            })?;
            ask_portal(&bus, "Start", &|token| {
                let o = dict(&[("handle_token", token)]);
                Variant::tuple_from_iter([handle.clone(), "".to_variant(), o])
            })?;
            Some((bus, session))
        })
        .ok()
        .flatten()
}

fn portal_key(sym: u32, down: bool) {
    let mut session = SESSION.lock().unwrap();
    let Some((bus, path)) = &*session else { return };
    let Ok(handle) = gtk::glib::variant::ObjectPath::try_from(path.clone()) else {
        return;
    };
    let args = Variant::tuple_from_iter([
        handle.to_variant(),
        dict(&[]),
        (sym as i32).to_variant(),
        u32::from(down).to_variant(),
    ]);
    let sent = bus.call_sync(
        Some(PORTAL),
        PORTAL_PATH,
        REMOTE,
        "NotifyKeyboardKeysym",
        Some(&args),
        None,
        DBusCallFlags::NONE,
        2000,
        Cancellable::NONE,
    );
    // the user closed the session from the desktop: the next order asks again
    if sent.is_err() {
        *session = None;
    }
}

// ---- the accessibility bus ----

const ACCESSIBLE: &str = "org.a11y.atspi.Accessible";
const COMPONENT: &str = "org.a11y.atspi.Component";
const ACTION: &str = "org.a11y.atspi.Action";
const TEXT: &str = "org.a11y.atspi.Text";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

// AtspiStateType
const ACTIVE: u32 = 1;
const EDITABLE: u32 = 7;
const ENABLED: u32 = 8;
const FOCUSED: u32 = 12;
const SENSITIVE: u32 = 24;
const SHOWING: u32 = 25;
const READ_ONLY: u32 = 43;
// AtspiRole
const PASSWORD: u32 = 40;

/// A control, by its address on the accessibility bus.
#[derive(Clone, PartialEq)]
pub struct El {
    bus: String,
    path: String,
}

static BUS: Mutex<Option<DBusConnection>> = Mutex::new(None);

/// Connected at the first use: from then on the apps describe their windows, which costs them a little.
fn bus() -> Option<DBusConnection> {
    let mut bus = BUS.lock().unwrap();
    if let Some(b) = bus.as_ref().filter(|b| !b.is_closed()) {
        return Some(b.clone());
    }
    let session = gio::bus_get_sync(BusType::Session, Cancellable::NONE).ok()?;
    let ask = |path: &str, iface: &str, method: &str, args: Option<&Variant>| {
        session.call_sync(
            Some("org.a11y.Bus"),
            path,
            iface,
            method,
            args,
            None,
            DBusCallFlags::NONE,
            3000,
            Cancellable::NONE,
        )
    };
    let on = ("org.a11y.Status", "IsEnabled", true.to_variant()).to_variant();
    let _ = ask("/org/a11y/bus", PROPERTIES, "Set", Some(&on));
    let address = ask("/org/a11y/bus", "org.a11y.Bus", "GetAddress", None).ok()?;
    let address = address.child_value(0);
    let flags =
        DBusConnectionFlags::AUTHENTICATION_CLIENT | DBusConnectionFlags::MESSAGE_BUS_CONNECTION;
    let b =
        DBusConnection::for_address_sync(address.str()?, flags, None, Cancellable::NONE).ok()?;
    b.set_exit_on_close(false);
    *bus = Some(b.clone());
    Some(b)
}

fn call(el: &El, iface: &str, method: &str, args: Option<Variant>) -> Option<Variant> {
    bus()?
        .call_sync(
            Some(&el.bus),
            &el.path,
            iface,
            method,
            args.as_ref(),
            None,
            DBusCallFlags::NONE,
            1000,
            Cancellable::NONE,
        )
        .ok()
}

fn prop(el: &El, iface: &str, name: &str) -> Option<Variant> {
    call(el, PROPERTIES, "Get", Some((iface, name).to_variant()))?
        .child_value(0)
        .as_variant()
}

/// (bus name, object path) as the bus gives them.
fn el_of(v: &Variant) -> Option<El> {
    let (bus, path) = (v.child_value(0), v.child_value(1));
    let el = El {
        bus: bus.str()?.to_owned(),
        path: path.str()?.to_owned(),
    };
    (!el.path.ends_with("/null")).then_some(el)
}

pub fn children(el: &El) -> Vec<El> {
    let Some(list) = call(el, ACCESSIBLE, "GetChildren", None) else {
        return Vec::new();
    };
    let list = list.child_value(0);
    (0..list.n_children())
        .filter_map(|i| el_of(&list.child_value(i)))
        .collect()
}

fn states(el: &El) -> Option<u64> {
    let v = call(el, ACCESSIBLE, "GetState", None)?.child_value(0);
    let part = |i: usize| (i < v.n_children()).then(|| v.child_value(i).get::<u32>());
    let part = |i| u64::from(part(i).flatten().unwrap_or(0));
    Some(part(0) | part(1) << 32)
}

fn on(states: u64, state: u32) -> bool {
    states & (1 << state) != 0
}

fn role(el: &El) -> u32 {
    call(el, ACCESSIBLE, "GetRole", None)
        .and_then(|v| v.child_value(0).get())
        .unwrap_or(0)
}

fn own_name(el: &El) -> String {
    prop(el, ACCESSIBLE, "Name")
        .and_then(|v| v.str().map(str::to_owned))
        .unwrap_or_default()
}

fn bus_pid(name: &str) -> u32 {
    let daemon = El {
        bus: "org.freedesktop.DBus".into(),
        path: "/org/freedesktop/DBus".into(),
    };
    let (iface, ask) = ("org.freedesktop.DBus", "GetConnectionUnixProcessID");
    call(&daemon, iface, ask, Some((name,).to_variant()))
        .and_then(|v| v.child_value(0).get())
        .unwrap_or(0)
}

fn apps() -> Vec<El> {
    children(&El {
        bus: "org.a11y.atspi.Registry".into(),
        path: "/org/a11y/atspi/accessible/root".into(),
    })
}

/// Wayland: the windows seen so far, whose place in the list is their number.
static FRAMES: Mutex<Vec<El>> = Mutex::new(Vec::new());

fn frame(h: Win) -> Option<El> {
    let i = usize::try_from(h.0).ok()?.checked_sub(1)?;
    FRAMES.lock().unwrap().get(i).cloned()
}

fn number(el: El) -> isize {
    let mut all = FRAMES.lock().unwrap();
    let i = all.iter().position(|e| *e == el).unwrap_or_else(|| {
        all.push(el);
        all.len() - 1
    });
    i as isize + 1
}

fn frames() -> Vec<isize> {
    let all = apps().into_iter().flat_map(|a| children(&a));
    all.map(number).collect()
}

fn active_frame() -> Option<isize> {
    // asked again and again while typing: the window seen last is most often still the one
    static LAST: Mutex<isize> = Mutex::new(0);
    let active = |h: isize| {
        let el = frame(Win(h))?;
        states(&el).filter(|s| on(*s, ACTIVE))
    };
    let mut last = LAST.lock().unwrap();
    if active(*last).is_none() {
        *last = frames()
            .into_iter()
            .find(|h| active(*h).is_some())
            .unwrap_or(0);
    }
    (*last != 0).then_some(*last)
}

/// Wayland: every 2 s, once Nemos has been asked to look at a window. Before that, no app is disturbed.
pub fn look_now(_app: &AppHandle) -> bool {
    static AT: Mutex<Option<Instant>> = Mutex::new(None);
    if BUS.lock().unwrap().is_none() {
        return false;
    }
    let mut at = AT.lock().unwrap();
    let due = at.is_none_or(|t| t.elapsed() > Duration::from_secs(2));
    if due {
        *at = Some(Instant::now());
    }
    due
}

/// The window on the accessibility bus, after the menus the app has open.
pub fn roots(h: Win) -> Vec<El> {
    if x().is_none() {
        return frame(h).into_iter().collect();
    }
    let (pid, title) = (pid(h), title(h));
    let tops: Vec<El> = apps()
        .into_iter()
        .filter(|a| bus_pid(&a.bus) == pid)
        .flat_map(|a| children(&a))
        .collect();
    let window = tops
        .iter()
        .find(|t| own_name(t) == title)
        .or_else(|| {
            let active = |t: &&El| states(t).is_some_and(|s| on(s, ACTIVE));
            tops.iter().find(active)
        })
        .cloned();
    // 41 and 69: a menu, a window without a frame
    let menus = tops.into_iter().filter(|t| matches!(role(t), 41 | 69));
    let menus = menus.filter(|t| Some(t) != window.as_ref());
    menus.chain(window.clone()).collect()
}

/// AtspiRole to the kinds of actions.rs.
fn kind_of(role: u32, editable: bool) -> Option<&'static str> {
    Some(match role {
        43 | 62 | 129 => "button",
        8 | 33 | 35 | 45 => "menu",
        37 => "tab",
        32 | 56 | 90 | 91 => "item",
        88 => "link",
        7 | 130 => "check",
        44 => "radio",
        11 => "combo",
        52 | 79 => "edit",
        // a text that cannot be written is only a text
        61 | 94 | 95 if editable => "document",
        _ => return None,
    })
}

/// None when it is not on screen.
pub fn look(el: &El) -> Option<Look> {
    let s = states(el).filter(|s| on(*s, SHOWING))?;
    let role = role(el);
    let editable = on(s, EDITABLE) && !on(s, READ_ONLY);
    Some(Look {
        kind: kind_of(role, editable),
        enabled: on(s, ENABLED) || on(s, SENSITIVE),
        password: role == PASSWORD,
        read_only: !editable,
    })
}

/// The element the user is in, in the window in front.
pub fn focused() -> Vec<El> {
    static LAST: Mutex<Option<El>> = Mutex::new(None);
    let still = |el: &El| states(el).is_some_and(|s| on(s, FOCUSED) && on(s, SHOWING));
    let mut last = LAST.lock().unwrap();
    if let Some(el) = last.as_ref().filter(|el| still(el)) {
        return vec![el.clone()];
    }
    *last = None;
    let until = Instant::now() + Duration::from_secs(3);
    let mut todo = roots(foreground());
    let mut left = 3000;
    while let Some(el) = todo.pop() {
        left -= 1;
        if left == 0 || Instant::now() > until {
            break;
        }
        let Some(s) = states(&el).filter(|s| on(*s, SHOWING)) else {
            continue;
        };
        let inside = children(&el);
        // the page around the field says it has the focus too
        if on(s, FOCUSED) && inside.is_empty() {
            *last = Some(el.clone());
            return vec![el];
        }
        if on(s, FOCUSED) {
            *last = Some(el);
        }
        todo.extend(inside.into_iter().rev());
    }
    last.iter().cloned().collect()
}

/// Its name, else the label beside it, else its description.
pub fn name(el: &El) -> String {
    let own = own_name(el);
    if !own.trim().is_empty() {
        return own;
    }
    let relations = call(el, ACCESSIBLE, "GetRelationSet", None).map(|v| v.child_value(0));
    let label = relations.and_then(|all| {
        // 2: "labelled by"
        let mut each = (0..all.n_children()).map(|i| all.child_value(i));
        let by = each.find(|r| r.child_value(0).get::<u32>() == Some(2))?;
        let to = by.child_value(1);
        (to.n_children() > 0).then(|| el_of(&to.child_value(0)))?
    });
    label
        .map(|l| own_name(&l))
        .filter(|n| !n.trim().is_empty())
        .or_else(|| prop(el, ACCESSIBLE, "Description").and_then(|v| v.str().map(str::to_owned)))
        .unwrap_or_default()
}

/// The texts of an element: its content, else its name.
pub fn said(el: &El, _look: &Look) -> Vec<String> {
    // the embedded objects of a text are elements of their own
    let text = call(el, TEXT, "GetText", Some((0i32, -1i32).to_variant()))
        .and_then(|v| v.child_value(0).str().map(|s| s.replace('\u{fffc}', "")))
        .filter(|t| !t.trim().is_empty());
    vec![text.unwrap_or_else(|| own_name(el))]
}

pub fn el_rect(el: &El) -> Option<RECT> {
    // 0: on the screen. shortcut: GTK counts in points on a scaled screen, multiply if a circle ever misses
    let v = call(el, COMPONENT, "GetExtents", Some((0u32,).to_variant()))?;
    rect_of(v.child_value(0).get()?)
}

fn rect_of((x, y, w, h): (i32, i32, i32, i32)) -> Option<RECT> {
    (h > 0).then_some(RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    })
}

/// None when it has no text to change.
pub fn fill(el: &El, text: &str) -> Option<Result<(), String>> {
    call(el, COMPONENT, "GrabFocus", None);
    let iface = "org.a11y.atspi.EditableText";
    let done = call(el, iface, "SetTextContents", Some((text,).to_variant()))?;
    Some(if done.child_value(0).get() == Some(true) {
        Ok(())
    } else {
        Err("AT-SPI".into())
    })
}

/// None when it offers nothing to click.
pub fn click(el: &El) -> Option<Result<(), String>> {
    let count: i32 = prop(el, ACTION, "NActions")
        .and_then(|v| v.get())
        .unwrap_or(0);
    let done = if count > 0 {
        let named = |i: &i32| {
            let n = call(el, ACTION, "GetName", Some((*i,).to_variant()));
            let n = n.and_then(|v| v.child_value(0).str().map(str::to_lowercase));
            let n = n.unwrap_or_default();
            ["click", "press", "activate", "jump", "toggle"].contains(&n.as_str())
        };
        let i = (0..count.min(10)).find(named).unwrap_or(0);
        call(el, ACTION, "DoAction", Some((i,).to_variant()))
    } else {
        call(el, COMPONENT, "GrabFocus", None)
    }?;
    Some(if done.child_value(0).get() == Some(true) {
        Ok(())
    } else {
        Err("AT-SPI".into())
    })
}

/// The text selected in an element and in those inside it: a page holds one selection per paragraph.
/// Not the mouse selection of X11, which may still be the one of another app.
pub fn selection(el: &El) -> Option<String> {
    let until = Instant::now() + Duration::from_secs(2);
    let (mut out, mut left) = (String::new(), 2000);
    let mut todo = vec![el.clone()];
    while let Some(el) = todo.pop() {
        left -= 1;
        if left == 0 || Instant::now() > until || out.len() > crate::screen::TEXT_MAX * 4 {
            break;
        }
        if role(&el) == PASSWORD {
            continue;
        }
        let count = call(&el, TEXT, "GetNSelections", None);
        let count: i32 = count.and_then(|v| v.child_value(0).get()).unwrap_or(0);
        for i in 0..count.clamp(0, 100) {
            let range = call(&el, TEXT, "GetSelection", Some((i,).to_variant()));
            let Some((from, to)) = range.and_then(|v| v.get::<(i32, i32)>()) else {
                continue;
            };
            let text = call(&el, TEXT, "GetText", Some((from, to).to_variant()));
            let text = text.and_then(|v| v.child_value(0).str().map(str::to_owned));
            // the embedded objects of a text are elements of their own
            let text = text.unwrap_or_default().replace('\u{fffc}', "");
            if !text.trim().is_empty() {
                out += &text;
                out.push('\n');
            }
        }
        todo.extend(children(&el).into_iter().rev());
    }
    Some(out.trim_end().to_owned())
}

/// X11 knows no text cursor: it comes from the app's controls.
pub fn caret(_h: Win) -> Option<RECT> {
    None
}

/// The text cursor of the focused field.
pub fn caret_in(_h: Win) -> Option<RECT> {
    let el = focused().into_iter().next()?;
    let at: i32 = prop(&el, TEXT, "CaretOffset")?.get()?;
    let around = |i: i32| {
        let args = (i, 0u32).to_variant();
        rect_of(call(&el, TEXT, "GetCharacterExtents", Some(args))?.get()?)
    };
    // after the last character, there is none to measure
    around(at).or_else(|| {
        let r = around(at.checked_sub(1).filter(|i| *i >= 0)?)?;
        Some(RECT { left: r.right, ..r })
    })
}

// ---- calls (#642) ----

/// A sound server that does not answer must not hold the watcher.
const PACTL_LIMIT: Duration = Duration::from_secs(2);

/// One recording or playing stream, as PulseAudio or PipeWire describes it.
#[derive(Default)]
struct Stream {
    source: u64,
    corked: bool,
    props: HashMap<String, String>,
}

/// What pactl prints; None without pactl, on an error or past the time limit.
fn pactl(args: &[&str]) -> Option<String> {
    let mut child = Command::new("pactl")
        .args(args)
        // the text form is translated otherwise
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut out = child.stdout.take()?;
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let mut said = Vec::new();
        if out.read_to_end(&mut said).is_ok() {
            let _ = tx.send(said);
        }
    });
    let said = rx.recv_timeout(PACTL_LIMIT);
    if said.is_err() {
        let _ = child.kill();
    }
    // always waited for, so no dead process is left behind
    let ok = child.wait().is_ok_and(|s| s.success());
    match said {
        Ok(said) if ok => Some(String::from_utf8_lossy(&said).into_owned()),
        _ => None,
    }
}

/// `pactl -f json list source-outputs` (or `sink-inputs`); None when it is not JSON.
fn json_streams(said: &str) -> Option<Vec<Stream>> {
    let list: serde_json::Value = serde_json::from_str(said).ok()?;
    let stream = |v: &serde_json::Value| Stream {
        source: v["source"].as_u64().unwrap_or_default(),
        corked: v["corked"].as_bool().unwrap_or_default(),
        props: v["properties"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned())))
            .collect(),
    };
    Some(list.as_array()?.iter().map(stream).collect())
}

/// `LC_ALL=C pactl list source-outputs` (or `sink-inputs`), for the versions without JSON.
fn text_streams(said: &str) -> Vec<Stream> {
    let mut all: Vec<Stream> = Vec::new();
    for line in said.lines() {
        if line.starts_with("Source Output #") || line.starts_with("Sink Input #") {
            all.push(Stream::default());
            continue;
        }
        let Some(stream) = all.last_mut() else {
            continue;
        };
        let line = line.trim();
        if let Some(n) = line.strip_prefix("Source: ") {
            stream.source = n.parse().unwrap_or_default();
        } else if let Some(c) = line.strip_prefix("Corked: ") {
            stream.corked = c == "yes";
        } else if let Some((key, value)) = line.split_once(" = ") {
            let value = value.trim_matches('"');
            stream.props.insert(key.to_owned(), value.to_owned());
        }
    }
    all
}

/// The sources that only carry what the computer plays, from `pactl list short sources`.
fn monitors(said: &str) -> HashSet<u64> {
    said.lines()
        .filter_map(|line| {
            let mut columns = line.split('\t');
            let index = columns.next()?.parse().ok()?;
            columns.next()?.ends_with(".monitor").then_some(index)
        })
        .collect()
}

/// Name of the call app a program, an application id or a stream name stands for.
fn call_name(known_as: &str) -> Option<String> {
    let name = match known_as.to_lowercase().as_str() {
        "zoom" | "zoom voiceengine" | "us.zoom.zoom" => "Zoom",
        "teams" | "teams-for-linux" | "com.github.ismaelmartinez.teams_for_linux" => "Teams",
        "webex" | "ciscocollabhost" => "Webex",
        "slack" | "com.slack.slack" => "Slack",
        "discord"
        | "discordcanary"
        | "discordptb"
        | "com.discordapp.discord"
        | "vesktop"
        | "dev.vencord.vesktop" => "Discord",
        "whatsapp-for-linux"
        | "wasistlos"
        | "com.github.eneshecan.whatsappforlinux"
        | "zapzap"
        | "com.rtosta.zapzap" => "WhatsApp",
        "signal" | "signal-desktop" | "org.signal.signal" => "Signal",
        "skype" | "skypeforlinux" | "com.skype.client" => "Skype",
        "chrome"
        | "google-chrome"
        | "google chrome"
        | "google chrome input"
        | "com.google.chrome" => "Google Chrome",
        "chromium" | "chromium-browser" | "org.chromium.chromium" => "Chromium",
        "firefox" | "firefox-bin" | "firefox-esr" | "org.mozilla.firefox" => "Firefox",
        "msedge" | "microsoft-edge" | "com.microsoft.edge" => "Microsoft Edge",
        "brave" | "brave-browser" | "com.brave.browser" => "Brave",
        "vivaldi" | "vivaldi-bin" | "com.vivaldi.vivaldi" => "Vivaldi",
        "opera" | "com.opera.opera" => "Opera",
        _ => return None,
    };
    Some(name.to_owned())
}

/// The call app among the streams really listening to a microphone. Nemos records through
/// parec or pw-record and its page through WebKit: none of those names is a call app.
fn call_in(streams: &[Stream], monitors: &HashSet<u64>, me: u32) -> Option<String> {
    let me = me.to_string();
    streams.iter().find_map(|s| {
        let prop = |key: &str| s.props.get(key).map(String::as_str);
        // paused, the computer's own sound, or a level meter
        if s.corked
            || monitors.contains(&s.source)
            || prop("stream.capture.sink") == Some("true")
            || prop("stream.monitor") == Some("true")
            || prop("application.process.id") == Some(me.as_str())
        {
            return None;
        }
        stream_app(s)
    })
}

fn stream_app(s: &Stream) -> Option<String> {
    // the Flatpak id first: inside one, Chromium's program is called « chrome » too
    [
        "pipewire.access.portal.app_id",
        "application.id",
        "application.process.binary",
        "application.name",
    ]
    .into_iter()
    .find_map(|key| call_name(s.props.get(key)?))
}

/// The call app whose microphone is open (#642), asked to PulseAudio or PipeWire through pactl.
/// Without pactl there is no answer, and nothing to report.
pub fn call_app() -> Option<String> {
    let streams = streams_of("source-outputs")?;
    if streams.is_empty() {
        return None;
    }
    let sources = pactl(&["list", "short", "sources"]).unwrap_or_default();
    call_in(&streams, &monitors(&sources), std::process::id())
}

/// Is this app playing sound (#756)? A paused stream does not count; a silent one does.
pub fn plays(app: &str) -> bool {
    plays_in(&streams_of("sink-inputs").unwrap_or_default(), app)
}

fn plays_in(streams: &[Stream], app: &str) -> bool {
    streams
        .iter()
        .any(|s| !s.corked && stream_app(s).as_deref() == Some(app))
}

fn streams_of(kind: &str) -> Option<Vec<Stream>> {
    pactl(&["-f", "json", "list", kind])
        .and_then(|s| json_streams(&s))
        // before PulseAudio 16, pactl has no JSON
        .or_else(|| pactl(&["list", kind]).map(|s| text_streams(&s)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_becomes_keys_or_a_paste() {
        // q/Q/@ in the French way: the third level is in the fifth column
        let sym = |c| Keysym::from_char(c).raw();
        let map = Keymap {
            first: 8,
            map: GetKeyboardMappingReply {
                keysyms_per_keycode: 6,
                sequence: 0,
                keysyms: vec![
                    sym('q'),
                    sym('Q'),
                    sym('й'),
                    sym('Й'),
                    sym('@'),
                    sym('Ω'), //
                    RETURN,
                    0,
                    0,
                    0,
                    0,
                    0,
                ],
            },
        };
        assert_eq!(
            map.text("qQ@\r\n", true),
            Some(vec![(8, 0), (8, 1), (8, 2), (9, 1)])
        );
        assert_eq!(map.text("й", false), None);
    }

    // as `pactl list short sources` prints them
    const SOURCES: &str =
        "57\talsa_output.pci.analog-stereo.monitor\tPipeWire\ts32le 2ch 48000Hz\tRUNNING\n\
        58\talsa_input.pci.analog-stereo\tPipeWire\ts32le 2ch 48000Hz\tRUNNING\n";

    fn json(source: u64, corked: bool, binary: &str, name: &str) -> String {
        format!(
            r#"{{"index":1,"driver":"PipeWire","source":{source},"corked":{corked},"mute":false,
            "properties":{{"application.name":"{name}","application.process.binary":"{binary}",
            "application.process.id":"4242"}}}}"#
        )
    }

    fn heard(streams: &[String]) -> Option<String> {
        let streams = json_streams(&format!("[{}]", streams.join(","))).unwrap();
        call_in(&streams, &monitors(SOURCES), 1)
    }

    #[test]
    fn a_call_is_found_in_the_json_of_pactl() {
        let zoom = json(58, false, "zoom", "ZOOM VoiceEngine");
        assert_eq!(heard(&[zoom]).as_deref(), Some("Zoom"));
        let chrome = json(58, false, "chrome", "Google Chrome input");
        assert_eq!(heard(&[chrome]).as_deref(), Some("Google Chrome"));
        assert_eq!(heard(&[]), None);
        assert!(json_streams("Source Output #1").is_none());
    }

    #[test]
    fn the_computers_sound_a_pause_and_nemos_are_no_call() {
        // recording what is played, not the microphone
        assert_eq!(heard(&[json(57, false, "zoom", "Zoom")]), None);
        assert_eq!(
            heard(&[json(58, true, "Discord", "WEBRTC VoiceEngine")]),
            None
        );
        let nemos = [
            json(58, false, "parec", "parec"),
            json(57, false, "pw-record", "pw-record"),
            json(58, false, "WebKitWebProcess", "Nemos"),
        ];
        assert_eq!(heard(&nemos), None);
        // and a real call beside them is still found
        let mut with_call = nemos.to_vec();
        with_call.push(json(58, false, "Discord", "WEBRTC VoiceEngine"));
        assert_eq!(heard(&with_call).as_deref(), Some("Discord"));
        let own = json_streams(&format!("[{}]", json(58, false, "zoom", "Zoom"))).unwrap();
        assert_eq!(call_in(&own, &monitors(SOURCES), 4242), None);
    }

    #[test]
    fn a_call_is_found_in_the_text_of_pactl() {
        let said = "Source Output #71\n\
            \tDriver: protocol-native.c\n\
            \tSource: 57\n\
            \tCorked: no\n\
            \tProperties:\n\
            \t\tapplication.process.binary = \"zoom\"\n\
            \n\
            Source Output #72\n\
            \tDriver: protocol-native.c\n\
            \tSource: 58\n\
            \tCorked: no\n\
            \tVolume: mono: 65536 / 100% / 0.00 dB\n\
            \t        balance 0.00\n\
            \tProperties:\n\
            \t\tapplication.name = \"Chromium input\"\n\
            \t\tapplication.process.binary = \"chrome\"\n\
            \t\tpipewire.access.portal.app_id = \"org.chromium.Chromium\"\n";
        let streams = text_streams(said);
        assert_eq!(streams.len(), 2);
        assert_eq!(
            call_in(&streams, &monitors(SOURCES), 1).as_deref(),
            Some("Chromium")
        );
        assert!(text_streams("").is_empty());
        let playing = text_streams(&said.replace("Source Output", "Sink Input"));
        assert!(plays_in(&playing, "Chromium") && !plays_in(&playing, "Firefox"));
        let paused = text_streams(&said.replace("Corked: no", "Corked: yes"));
        assert!(!plays_in(&paused, "Chromium"));
    }

    /// The whole chain on a real X11 session with an accessible window: ci.yml opens one.
    #[test]
    #[ignore]
    fn reads_and_clicks_a_real_window() {
        let h = (0..50)
            .find_map(|_| {
                std::thread::sleep(Duration::from_millis(200));
                find_app_window("yad").filter(|h| !roots(*h).is_empty())
            })
            .expect("yad");
        assert_eq!(title(h), "Essai Nemos");
        activate(h);
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(foreground(), h);
        assert!(capture(h).is_some_and(|b| b.width() > 50));
        let ui = Ui::new().unwrap();
        let mut found = Vec::new();
        ui.controls(h, &mut |el, kind| {
            found.push((kind, ui.name_of(&el), el));
            true
        });
        let list: Vec<_> = found.iter().map(|(k, n, _)| (*k, n.clone())).collect();
        let field = found
            .iter()
            .find(|(k, ..)| *k == "edit" || *k == "document");
        let (.., field) = field.unwrap_or_else(|| panic!("{list:?}"));
        assert!(matches!(ui.fill(field, "Bonjour"), Some(Ok(()))));
        assert!(!ui.password_focused());
        press(&[0x23]);
        std::thread::sleep(Duration::from_millis(200));
        // typed key by key on the layout of the test, at the end of what was filled
        let map = x().unwrap().keymap().unwrap();
        for (code, _) in map.text(" vous", false).unwrap() {
            x().unwrap().key(code, true);
            x().unwrap().key(code, false);
        }
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(said(field, &Look::default()), ["Bonjour vous"]);
        let ok = found
            .iter()
            .find(|(k, n, _)| *k == "button" && n.to_lowercase().contains("ok"));
        let (.., ok) = ok.unwrap_or_else(|| panic!("{list:?}"));
        assert!(matches!(ui.click(ok), Some(Ok(()))));
        std::thread::sleep(Duration::from_millis(500));
        assert!(!exists(h));
    }
}
