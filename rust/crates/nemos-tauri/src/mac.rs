// macOS: the windows of the other apps, the keyboard and the clipboard, behind the same functions as win.rs.
// Reading and typing need the Accessibility permission, pictures of windows the Screen Recording one.

use std::ffi::{c_void, CStr};
use std::io::Write;
use std::process::{Command, Stdio};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;

use core_foundation::array::{CFArray, CFArrayRef};
use core_foundation::base::{CFRange, CFType, CFTypeRef, TCFType};
use core_foundation::boolean::CFBoolean;
use core_foundation::dictionary::{CFDictionary, CFDictionaryRef};
use core_foundation::number::CFNumber;
use core_foundation::string::{CFString, CFStringRef};
use core_graphics::display::CGDisplay;
use core_graphics::event::{CGEvent, CGEventFlags, CGEventTapLocation, CGKeyCode};
use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
use core_graphics::geometry::{CGPoint, CGRect, CGSize};
use core_graphics::window::{
    copy_window_info, kCGNullWindowID, kCGWindowListExcludeDesktopElements, kCGWindowListOptionAll,
    kCGWindowListOptionIncludingWindow, kCGWindowListOptionOnScreenOnly,
};
use image::RgbImage;
use objc2_app_kit::NSWorkspace;
use tauri::AppHandle;

#[path = "unix.rs"]
mod unix;
pub use unix::*;

type AXError = i32;
type AXRef = CFTypeRef;

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrustedWithOptions(options: CFDictionaryRef) -> bool;
    fn AXUIElementCreateApplication(pid: i32) -> AXRef;
    fn AXUIElementSetMessagingTimeout(el: AXRef, seconds: f32) -> AXError;
    fn AXUIElementCopyAttributeValue(el: AXRef, name: CFStringRef, out: *mut CFTypeRef) -> AXError;
    fn AXUIElementSetAttributeValue(el: AXRef, name: CFStringRef, value: CFTypeRef) -> AXError;
    fn AXUIElementIsAttributeSettable(el: AXRef, name: CFStringRef, out: *mut u8) -> AXError;
    fn AXUIElementCopyParameterizedAttributeValue(
        el: AXRef,
        name: CFStringRef,
        arg: CFTypeRef,
        out: *mut CFTypeRef,
    ) -> AXError;
    fn AXUIElementCopyActionNames(el: AXRef, out: *mut CFArrayRef) -> AXError;
    fn AXUIElementPerformAction(el: AXRef, name: CFStringRef) -> AXError;
    fn AXValueGetValue(value: CFTypeRef, kind: u32, out: *mut c_void) -> bool;
    fn CGEventSourceKeyState(state: i32, key: CGKeyCode) -> bool;
    fn CGEventSourceButtonState(state: i32, button: u32) -> bool;
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
}

extern "C" {
    fn proc_pidpath(pid: i32, buffer: *mut c_void, size: u32) -> i32;
}

// AXValueType
const POINT: u32 = 1;
const SIZE: u32 = 2;
const RECTANGLE: u32 = 3;
const RANGE: u32 = 4;

// ---- the windows ----

pub fn sees_windows() -> bool {
    true
}

pub fn look_now(_app: &AppHandle) -> bool {
    true
}

/// What the system says of a window.
struct Info {
    id: isize,
    pid: i32,
    layer: i32,
    on_screen: bool,
    title: String,
    /// In points.
    at: CGRect,
}

fn infos(option: u32, window: u32) -> Vec<Info> {
    let Some(list) = copy_window_info(option, window) else {
        return Vec::new();
    };
    let get = |d: &CFDictionary<CFString, CFType>, k: &'static str| {
        d.find(CFString::from_static_string(k)).map(|v| v.clone())
    };
    let number = |v: Option<CFType>| v?.downcast::<CFNumber>()?.to_i64();
    list.iter()
        .filter_map(|item| {
            let d: CFDictionary<CFString, CFType> =
                unsafe { TCFType::wrap_under_get_rule(*item as CFDictionaryRef) };
            let bounds = get(&d, "kCGWindowBounds")?.downcast::<CFDictionary>()?;
            Some(Info {
                id: number(get(&d, "kCGWindowNumber"))? as isize,
                pid: number(get(&d, "kCGWindowOwnerPID"))? as i32,
                layer: number(get(&d, "kCGWindowLayer"))? as i32,
                on_screen: get(&d, "kCGWindowIsOnscreen")
                    .and_then(|v| v.downcast::<CFBoolean>())
                    .is_some_and(bool::from),
                title: get(&d, "kCGWindowName")
                    .and_then(|v| v.downcast::<CFString>())
                    .map(|s| s.to_string())
                    .unwrap_or_default(),
                at: CGRect::from_dict_representation(&bounds)?,
            })
        })
        .collect()
}

fn info(h: Win) -> Option<Info> {
    if h.0 <= 0 {
        return None;
    }
    let find = |list: Vec<Info>| list.into_iter().find(|i| i.id == h.0);
    // this short query leaves out minimised windows and those of another Space, which
    // `windows()` lists and `activate` brings back: look them up in the full list then
    find(infos(kCGWindowListOptionIncludingWindow, h.0 as u32))
        .or_else(|| find(infos(kCGWindowListOptionAll, kCGNullWindowID)))
}

/// The ordinary windows on screen, the one on top first; not the specks some apps keep there.
fn on_screen() -> impl Iterator<Item = Info> {
    let option = kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements;
    let list = infos(option, kCGNullWindowID).into_iter();
    list.filter(|i| i.layer == 0 && i.at.size.width > 40.0 && i.at.size.height > 40.0)
}

pub fn foreground() -> Win {
    let app = NSWorkspace::sharedWorkspace().frontmostApplication();
    let Some(pid) = app.map(|a| a.processIdentifier()) else {
        return Win(0);
    };
    Win(on_screen().find(|i| i.pid == pid).map_or(0, |i| i.id))
}

pub fn windows() -> Vec<Win> {
    let mut all: Vec<Win> = on_screen().map(|i| Win(i.id)).collect();
    // then the hidden and minimised ones, which `activate` brings back
    let rest = infos(
        kCGWindowListOptionAll | kCGWindowListExcludeDesktopElements,
        kCGNullWindowID,
    );
    let rest = rest.into_iter().filter(|i| {
        !i.on_screen && i.layer == 0 && i.at.size.width > 100.0 && i.at.size.height > 100.0
    });
    all.extend(rest.map(|i| Win(i.id)));
    all
}

pub fn is_app(h: Win) -> bool {
    let system = ["", "dock", "windowserver", "windowmanager", "loginwindow"];
    !system.contains(&process(h).as_str())
}

pub fn exists(h: Win) -> bool {
    info(h).is_some()
}

/// Minimised, or not on screen.
pub fn hidden(h: Win) -> bool {
    info(h).is_none_or(|i| !i.on_screen)
}

pub fn title(h: Win) -> String {
    let Some(i) = info(h) else {
        return String::new();
    };
    // the system only gives the titles with the Screen Recording permission, the app with the other one
    if i.title.is_empty() {
        ax_window(&i)
            .map(|w| text_of(&w, "AXTitle"))
            .unwrap_or_default()
    } else {
        i.title
    }
}

pub fn pid(h: Win) -> u32 {
    info(h).map_or(0, |i| i.pid as u32)
}

/// Every name the settings may know the window's app by, in lower case: « google chrome », then its program.
pub fn names(h: Win) -> Vec<String> {
    let pid = pid(h);
    if pid == 0 {
        return Vec::new();
    }
    let mut path = [0u8; 4096];
    let n = unsafe { proc_pidpath(pid as i32, path.as_mut_ptr().cast(), 4096) };
    if n <= 0 {
        return Vec::new();
    }
    let path = CStr::from_bytes_until_nul(&path)
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    names_of(&path)
}

fn names_of(path: &str) -> Vec<String> {
    let mut parts = path.split('/');
    let app = parts.clone().find_map(|p| p.strip_suffix(".app"));
    let program = parts.next_back();
    let mut out: Vec<String> = app.into_iter().chain(program).map(str::to_owned).collect();
    out.dedup();
    out
}

pub fn process(h: Win) -> String {
    names(h).into_iter().next().unwrap_or_default()
}

pub fn activate(h: Win) {
    let Some(i) = info(h) else { return };
    let yes = CFBoolean::true_value();
    if let Some(w) = ax_window(&i) {
        set(&w, "AXMinimized", CFBoolean::false_value().as_CFTypeRef());
        set(&w, "AXMain", yes.as_CFTypeRef());
        act(&w, "AXRaise");
    }
    set(&ax_app(i.pid), "AXFrontmost", yes.as_CFTypeRef());
}

pub fn minimize(h: Win) {
    if let Some(w) = info(h).and_then(|i| ax_window(&i)) {
        set(&w, "AXMinimized", CFBoolean::true_value().as_CFTypeRef());
    }
}

/// macOS counts in points, Nemos in pixels, as Tauri does: by the scale of the screen they are on.
fn scale_at(p: CGPoint) -> f64 {
    let on = CGDisplay::displays_with_point(p, 1).ok();
    let id = on.and_then(|(ids, _)| ids.first().copied());
    id.and_then(|id| CGDisplay::new(id).display_mode())
        .map_or(1.0, |m| {
            m.pixel_width() as f64 / (m.width() as f64).max(1.0)
        })
}

fn pixels(r: CGRect) -> RECT {
    let k = scale_at(r.origin);
    let px = |v: f64| (v * k).round() as i32;
    RECT {
        left: px(r.origin.x),
        top: px(r.origin.y),
        right: px(r.origin.x + r.size.width),
        bottom: px(r.origin.y + r.size.height),
    }
}

pub fn rect(h: Win) -> Option<RECT> {
    info(h).map(|i| pixels(i.at))
}

/// Whether the Screen Recording permission is given: without it `capture` has nothing to return.
pub fn capture_allowed() -> bool {
    unsafe { CGPreflightScreenCaptureAccess() }
}

pub fn capture(h: Win) -> Option<RgbImage> {
    if !unsafe { CGPreflightScreenCaptureAccess() } {
        // the system's own question, which it shows once
        unsafe { CGRequestScreenCaptureAccess() };
        return None;
    }
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let file = std::env::temp_dir().join(format!("nemos-{}-{n}.jpg", std::process::id()));
    let done = Command::new("/usr/sbin/screencapture")
        .args(["-x", "-o", "-t", "jpg", "-l", &h.0.to_string()])
        .arg(&file)
        .stdin(Stdio::null())
        .status();
    let read = std::fs::read(&file).ok();
    let _ = std::fs::remove_file(&file);
    if !done.is_ok_and(|s| s.success()) {
        return None;
    }
    image::load_from_memory(&read?).ok().map(|i| i.to_rgb8())
}

// ---- the keyboard and the mouse ----

/// kCGEventSourceStateCombinedSessionState
const STATE: i32 = 0;

fn source() -> Option<CGEventSource> {
    CGEventSource::new(CGEventSourceStateID::CombinedSessionState).ok()
}

pub fn mouse() -> (i32, i32) {
    let Some(p) = source()
        .and_then(|s| CGEvent::new(s).ok())
        .map(|e| e.location())
    else {
        return (0, 0);
    };
    let k = scale_at(p);
    ((p.x * k) as i32, (p.y * k) as i32)
}

/// The main button of the mouse is held.
pub fn clicking() -> bool {
    unsafe { CGEventSourceButtonState(STATE, 0) }
}

/// The key of a Windows key code, the language of `Machine` and `key_combo`.
/// shortcut: letters by their place on a QWERTY keyboard; `press` corrects the ones AZERTY moves.
fn key_of(vk: u32) -> Option<CGKeyCode> {
    Some(match vk {
        0x11 => 59,
        0x10 => 56,
        0x12 => 58,
        0x5B => 55,
        0x5C => 54,
        0x08 => 51,
        0x09 => 48,
        0x0D => 36,
        0x1B => 53,
        0x20 => 49,
        0x21 => 116,
        0x22 => 121,
        0x23 => 119,
        0x24 => 115,
        0x25 => 123,
        0x26 => 126,
        0x27 => 124,
        0x28 => 125,
        _ => return None,
    })
}

pub fn pressed(vk: u32) -> bool {
    let right = match vk {
        0x11 => Some(62),
        0x10 => Some(60),
        0x12 => Some(61),
        _ => None,
    };
    let down = |k| unsafe { CGEventSourceKeyState(STATE, k) };
    key_of(vk).into_iter().chain(right).any(down)
}

fn post(key: CGKeyCode, down: bool, flags: CGEventFlags, text: Option<&[u16]>) {
    let Some(e) = source().and_then(|s| CGEvent::new_keyboard_event(s, key, down).ok()) else {
        return;
    };
    if let Some(t) = text {
        e.set_string_from_utf16_unchecked(t);
    }
    // the event says which modifiers it has: the ones the user still holds do not count
    e.set_flags(flags);
    e.post(CGEventTapLocation::HID);
}

/// Ctrl of an order is Command here: Ctrl + C copies nothing on a Mac.
pub fn press(combo: &[u16]) {
    let mut flags = CGEventFlags::CGEventFlagNull;
    let mut last = None;
    for vk in combo {
        match vk {
            0x11 => flags |= CGEventFlags::CGEventFlagCommand,
            0x10 => flags |= CGEventFlags::CGEventFlagShift,
            0x12 => flags |= CGEventFlags::CGEventFlagAlternate,
            vk => last = Some(u32::from(*vk)),
        }
    }
    let Some(vk) = last else { return };
    // Control + Tab changes tab on a Mac too, Command + Tab changes app
    if vk == 0x09 && flags.contains(CGEventFlags::CGEventFlagCommand) {
        flags.remove(CGEventFlags::CGEventFlagCommand);
        flags |= CGEventFlags::CGEventFlagControl;
    }
    let (key, letter) = match key_of(vk) {
        Some(k) => (k, None),
        // a menu shortcut goes by the letter the event carries, wherever its key is
        None => (
            letter_key(vk),
            Some([(vk as u8).to_ascii_lowercase().into()]),
        ),
    };
    let text = letter.as_ref().map(|l: &[u16; 1]| l.as_slice());
    post(key, true, flags, text);
    post(key, false, flags, text);
}

/// The key a letter is on, for the layout in use.
fn letter_key(vk: u32) -> CGKeyCode {
    const QWERTY: [(char, CGKeyCode); 26] = [
        ('A', 0),
        ('B', 11),
        ('C', 8),
        ('D', 2),
        ('E', 14),
        ('F', 3),
        ('G', 5),
        ('H', 4),
        ('I', 34),
        ('J', 38),
        ('K', 40),
        ('L', 37),
        ('M', 46),
        ('N', 45),
        ('O', 31),
        ('P', 35),
        ('Q', 12),
        ('R', 15),
        ('S', 1),
        ('T', 17),
        ('U', 32),
        ('V', 9),
        ('W', 13),
        ('X', 7),
        ('Y', 16),
        ('Z', 6),
    ];
    let c = char::from(vk as u8);
    // what each key types now, without any modifier
    let typed = QWERTY.iter().find(|(_, k)| {
        let e = source().and_then(|s| CGEvent::new_keyboard_event(s, *k, true).ok());
        e.is_some_and(|e| typed_by(&e) == Some(c.to_ascii_lowercase()))
    });
    typed
        .or_else(|| QWERTY.iter().find(|(l, _)| *l == c))
        .map_or(0, |(_, k)| *k)
}

fn typed_by(e: &CGEvent) -> Option<char> {
    use foreign_types::ForeignType;
    extern "C" {
        fn CGEventKeyboardGetUnicodeString(
            event: *mut c_void,
            max: usize,
            len: *mut usize,
            out: *mut u16,
        );
    }
    let (mut len, mut out) = (0, [0u16; 4]);
    unsafe { CGEventKeyboardGetUnicodeString(e.as_ptr().cast(), 4, &mut len, out.as_mut_ptr()) };
    char::from_u32(u32::from(out[0])).filter(|_| len == 1)
}

/// Nothing stays held: every event carries its own modifiers.
pub fn release_modifiers() {}

/// Simulated keystrokes rather than a paste: the clipboard is left untouched. Stops, and says false, once `go_on` does.
pub fn type_text(_app: &AppHandle, text: &str, go_on: impl Fn() -> bool) -> bool {
    type_keys(text, false, go_on)
}

/// Same, with Shift + Enter for a line break: a chat app never sends the message, the user does.
pub fn type_draft(_app: &AppHandle, text: &str, go_on: impl Fn() -> bool) -> bool {
    type_keys(text, true, go_on)
}

fn type_keys(text: &str, shift_enter: bool, go_on: impl Fn() -> bool) -> bool {
    let none = CGEventFlags::CGEventFlagNull;
    let enter = if shift_enter {
        CGEventFlags::CGEventFlagShift
    } else {
        none
    };
    for (i, line) in text.replace('\r', "").split('\n').enumerate() {
        if i > 0 {
            if !go_on() {
                return false;
            }
            post(36, true, enter, None);
            post(36, false, enter, None);
            std::thread::sleep(Duration::from_millis(5));
        }
        for part in pieces(line) {
            if !go_on() {
                return false;
            }
            post(0, true, none, Some(&part));
            post(0, false, none, Some(&part));
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    true
}

/// One event carries at most 20 units; a character is never cut in two.
fn pieces(line: &str) -> Vec<Vec<u16>> {
    let mut out: Vec<Vec<u16>> = Vec::new();
    for c in line.chars() {
        let mut b = [0; 2];
        let units = c.encode_utf16(&mut b);
        match out.last_mut().filter(|l| l.len() + units.len() <= 20) {
            Some(l) => l.extend_from_slice(units),
            None => out.push(units.to_vec()),
        }
    }
    out
}

// ---- the clipboard ----

/// A message on its own, before any window of Nemos exists. Waits for the user to close it.
pub fn alert(title: &str, text: &str) {
    let _ = Command::new("osascript")
        .args(["-e", "on run argv"])
        .args([
            "-e",
            "display alert (item 1 of argv) message (item 2 of argv)",
        ])
        .args(["-e", "end run", title, text])
        .status();
}

pub fn clipboard(_app: &AppHandle) -> String {
    let out = Command::new("/usr/bin/pbpaste")
        .env("LC_CTYPE", "UTF-8")
        .stdin(Stdio::null())
        .output();
    out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

pub fn copy(_app: &AppHandle, text: &str) {
    let child = Command::new("/usr/bin/pbcopy")
        .env("LC_CTYPE", "UTF-8")
        .stdin(Stdio::piped())
        .spawn();
    if let Ok(mut c) = child {
        if let Some(mut i) = c.stdin.take() {
            let _ = i.write_all(text.as_bytes());
        }
        let _ = c.wait();
    }
}

// ---- the accessibility tree ----

pub type El = CFType;

/// Reading and typing both need the permission. The system's question comes up once per launch.
pub fn prepare(_typing: bool) -> Result<(), (&'static str, &'static str)> {
    static ASKED: AtomicBool = AtomicBool::new(false);
    let ask = !ASKED.swap(true, Ordering::Relaxed);
    let options = CFDictionary::from_CFType_pairs(&[(
        CFString::from_static_string("AXTrustedCheckOptionPrompt"),
        CFBoolean::from(ask),
    )]);
    if unsafe { AXIsProcessTrustedWithOptions(options.as_concrete_TypeRef()) } {
        return Ok(());
    }
    Err((
        "macOS n'autorise pas encore Nemos à lire et à écrire dans les autres applis : active Nemos dans Réglages Système > Confidentialité et sécurité > Accessibilité, puis redemande-moi.",
        "macOS doesn't let Nemos read or type in other apps yet: turn Nemos on in System Settings > Privacy & Security > Accessibility, then ask again.",
    ))
}

fn get(el: &El, name: &str) -> Option<CFType> {
    let mut out: CFTypeRef = null_mut::<c_void>();
    let name = CFString::new(name);
    let e = unsafe {
        AXUIElementCopyAttributeValue(el.as_CFTypeRef(), name.as_concrete_TypeRef(), &mut out)
    };
    (e == 0 && !out.is_null()).then(|| unsafe { TCFType::wrap_under_create_rule(out) })
}

fn text_of(el: &El, name: &str) -> String {
    get(el, name)
        .and_then(|v| v.downcast::<CFString>())
        .map(|s| s.to_string())
        .unwrap_or_default()
}

fn flag(el: &El, name: &str) -> Option<bool> {
    get(el, name)?.downcast::<CFBoolean>().map(bool::from)
}

fn list(el: &El, name: &str) -> Vec<El> {
    let Some(a) = get(el, name).and_then(|v| v.downcast::<CFArray>()) else {
        return Vec::new();
    };
    a.iter()
        .map(|p| unsafe { TCFType::wrap_under_get_rule(*p as CFTypeRef) })
        .collect()
}

fn set(el: &El, name: &str, value: CFTypeRef) -> AXError {
    let name = CFString::new(name);
    unsafe { AXUIElementSetAttributeValue(el.as_CFTypeRef(), name.as_concrete_TypeRef(), value) }
}

fn act(el: &El, name: &str) -> AXError {
    let name = CFString::new(name);
    unsafe { AXUIElementPerformAction(el.as_CFTypeRef(), name.as_concrete_TypeRef()) }
}

/// A point, a size, a rectangle or a range out of the box macOS puts them in.
fn unbox<T: Default>(v: &CFType, kind: u32) -> Option<T> {
    let mut out = T::default();
    let done = unsafe {
        AXValueGetValue(
            v.as_CFTypeRef(),
            kind,
            (&mut out as *mut T).cast::<c_void>(),
        )
    };
    done.then_some(out)
}

fn ax_app(pid: i32) -> El {
    unsafe {
        let el: El = TCFType::wrap_under_create_rule(AXUIElementCreateApplication(pid));
        AXUIElementSetMessagingTimeout(el.as_CFTypeRef(), 1.0);
        el
    }
}

fn frame_of(el: &El) -> Option<CGRect> {
    let origin: CGPoint = unbox(&get(el, "AXPosition")?, POINT)?;
    let size: CGSize = unbox(&get(el, "AXSize")?, SIZE)?;
    Some(CGRect::new(&origin, &size))
}

/// The same window for the accessibility tree: the one at the same place.
fn ax_window(i: &Info) -> Option<El> {
    let near = |a: f64, b: f64| (a - b).abs() < 2.0;
    let mut all = list(&ax_app(i.pid), "AXWindows");
    let at = all.iter().position(|w| {
        frame_of(w).is_some_and(|r| {
            near(r.origin.x, i.at.origin.x)
                && near(r.origin.y, i.at.origin.y)
                && near(r.size.width, i.at.size.width)
                && near(r.size.height, i.at.size.height)
        })
    });
    match at {
        Some(n) => Some(all.swap_remove(n)),
        // a minimised window has no place on the screen
        None if all.len() == 1 => all.pop(),
        None => None,
    }
}

/// The window, then the menu bar of its app.
pub fn roots(h: Win) -> Vec<El> {
    let Some(i) = info(h) else { return Vec::new() };
    let app = ax_app(i.pid);
    // Chrome and the apps made like it only describe their page once asked
    let yes = CFBoolean::true_value();
    set(&app, "AXManualAccessibility", yes.as_CFTypeRef());
    let window = ax_window(&i);
    window.into_iter().chain(get(&app, "AXMenuBar")).collect()
}

pub fn children(el: &El) -> Vec<El> {
    // the closed menus of the bar describe hundreds of entries nobody sees
    if text_of(el, "AXRole") == "AXMenuBarItem" && flag(el, "AXSelected") != Some(true) {
        return Vec::new();
    }
    list(el, "AXChildren")
}

fn kind_of(role: &str) -> Option<&'static str> {
    Some(match role {
        // a pop-up button is clicked, then its choice: nothing can be written in it
        "AXButton" | "AXPopUpButton" | "AXMenuButton" | "AXDisclosureTriangle" => "button",
        "AXMenuItem" | "AXMenuBarItem" => "menu",
        "AXRow" | "AXCell" => "item",
        "AXLink" => "link",
        "AXCheckBox" => "check",
        "AXRadioButton" => "radio",
        "AXComboBox" => "combo",
        "AXTextField" => "edit",
        "AXTextArea" => "document",
        _ => return None,
    })
}

/// None when it is gone.
pub fn look(el: &El) -> Option<Look> {
    let role = text_of(el, "AXRole");
    if role.is_empty() {
        return None;
    }
    let subrole = text_of(el, "AXSubrole");
    let kind = match (kind_of(&role), subrole.as_str()) {
        (Some("radio"), "AXTabButton") => Some("tab"),
        (k, _) => k,
    };
    let field = matches!(kind, Some("edit" | "document" | "combo"));
    Some(Look {
        // what has no size is not on screen
        kind: kind
            .filter(|_| frame_of(el).is_some_and(|r| r.size.width > 0.0 && r.size.height > 0.0)),
        enabled: flag(el, "AXEnabled").unwrap_or(true),
        password: subrole == "AXSecureTextField",
        read_only: field && !settable(el, "AXValue"),
    })
}

fn settable(el: &El, name: &str) -> bool {
    let (name, mut out) = (CFString::new(name), 0u8);
    let e = unsafe {
        AXUIElementIsAttributeSettable(el.as_CFTypeRef(), name.as_concrete_TypeRef(), &mut out)
    };
    e == 0 && out != 0
}

/// The element the user is in, in the window in front.
pub fn focused() -> Vec<El> {
    let pid = pid(foreground());
    let el = (pid != 0).then(|| get(&ax_app(pid as i32), "AXFocusedUIElement"));
    el.flatten().into_iter().collect()
}

/// Its title, else its description, else the label beside it, else its hint.
pub fn name(el: &El) -> String {
    let own = |n: &str| Some(text_of(el, n)).filter(|t| !t.trim().is_empty());
    own("AXTitle")
        .or_else(|| own("AXDescription"))
        .or_else(|| {
            let label = get(el, "AXTitleUIElement")?;
            Some(text_of(&label, "AXValue")).filter(|t| !t.trim().is_empty())
        })
        .or_else(|| own("AXPlaceholderValue"))
        .or_else(|| own("AXHelp"))
        .or_else(|| {
            // a row is known by its first text
            let row = matches!(text_of(el, "AXRole").as_str(), "AXRow" | "AXCell");
            row.then(|| first_text(el, 4))?
        })
        .unwrap_or_default()
}

fn first_text(el: &El, depth: usize) -> Option<String> {
    list(el, "AXChildren").iter().find_map(|c| {
        let t = text_of(c, "AXValue");
        if !t.trim().is_empty() {
            return Some(t);
        }
        (depth > 0).then(|| first_text(c, depth - 1))?
    })
}

/// The texts of an element: what it holds, else what it is called.
pub fn said(el: &El, _look: &Look) -> Vec<String> {
    let value = text_of(el, "AXValue");
    if !value.trim().is_empty() {
        return vec![value];
    }
    vec![text_of(el, "AXTitle"), text_of(el, "AXDescription")]
}

pub fn el_rect(el: &El) -> Option<RECT> {
    frame_of(el).map(pixels)
}

fn done(e: AXError) -> Result<(), String> {
    if e == 0 {
        Ok(())
    } else {
        Err(format!("AX {e}"))
    }
}

/// None when it has no text to change.
pub fn fill(el: &El, text: &str) -> Option<Result<(), String>> {
    if !settable(el, "AXValue") {
        return None;
    }
    set(el, "AXFocused", CFBoolean::true_value().as_CFTypeRef());
    Some(done(set(el, "AXValue", CFString::new(text).as_CFTypeRef())))
}

/// None when it offers nothing to click.
pub fn click(el: &El) -> Option<Result<(), String>> {
    let mut out: CFArrayRef = std::ptr::null();
    let e = unsafe { AXUIElementCopyActionNames(el.as_CFTypeRef(), &mut out) };
    let names: Vec<String> = if e == 0 && !out.is_null() {
        let a: CFArray<CFString> = unsafe { TCFType::wrap_under_create_rule(out) };
        a.iter().map(|s| s.to_string()).collect()
    } else {
        Vec::new()
    };
    for n in ["AXPress", "AXPick", "AXConfirm", "AXOpen"] {
        if names.iter().any(|x| x == n) {
            return Some(done(act(el, n)));
        }
    }
    let n = ["AXSelected", "AXFocused"]
        .into_iter()
        .find(|n| settable(el, n))?;
    Some(done(set(el, n, CFBoolean::true_value().as_CFTypeRef())))
}

/// The text selected in a field, or in the web page (Chrome and Safari only give it by its markers).
pub fn selection(el: &El) -> Option<String> {
    let own = text_of(el, "AXSelectedText");
    if !own.trim().is_empty() {
        return Some(own);
    }
    let range = get(el, "AXSelectedTextMarkerRange")?;
    let mut out: CFTypeRef = null_mut::<c_void>();
    let name = CFString::from_static_string("AXStringForTextMarkerRange");
    let e = unsafe {
        AXUIElementCopyParameterizedAttributeValue(
            el.as_CFTypeRef(),
            name.as_concrete_TypeRef(),
            range.as_CFTypeRef(),
            &mut out,
        )
    };
    if e != 0 || out.is_null() {
        return None;
    }
    let v: CFType = unsafe { TCFType::wrap_under_create_rule(out) };
    v.downcast::<CFString>().map(|s| s.to_string())
}

/// The system knows no text cursor: it comes from the app's controls.
pub fn caret(_h: Win) -> Option<RECT> {
    None
}

/// The text cursor of the focused field.
pub fn caret_in(_h: Win) -> Option<RECT> {
    let el = focused().into_iter().next()?;
    let range = get(&el, "AXSelectedTextRange")?;
    let r: CFRangeBox = unbox(&range, RANGE)?;
    let mut out: CFTypeRef = null_mut::<c_void>();
    let name = CFString::from_static_string("AXBoundsForRange");
    let e = unsafe {
        AXUIElementCopyParameterizedAttributeValue(
            el.as_CFTypeRef(),
            name.as_concrete_TypeRef(),
            range.as_CFTypeRef(),
            &mut out,
        )
    };
    if e != 0 || out.is_null() {
        return None;
    }
    let v: CFType = unsafe { TCFType::wrap_under_create_rule(out) };
    let b: CGRect = unbox(&v, RECTANGLE)?;
    // some apps answer an empty rectangle at the corner of the screen
    let mut b = (b.size.height > 0.0).then_some(b)?;
    if r.0.length == 0 {
        b.size.width = 1.0;
    }
    Some(pixels(b))
}

struct CFRangeBox(CFRange);
impl Default for CFRangeBox {
    fn default() -> Self {
        Self(CFRange::init(0, 0))
    }
}

// ---- Calls (#642): which app has the microphone open -------------------------------------------

#[repr(C)]
struct AudioAddress {
    selector: u32,
    scope: u32,
    element: u32,
}

#[link(name = "CoreAudio", kind = "framework")]
extern "C" {
    fn AudioObjectGetPropertyDataSize(
        id: u32,
        address: *const AudioAddress,
        qualifier_size: u32,
        qualifier: *const c_void,
        size: *mut u32,
    ) -> i32;
    fn AudioObjectGetPropertyData(
        id: u32,
        address: *const AudioAddress,
        qualifier_size: u32,
        qualifier: *const c_void,
        size: *mut u32,
        data: *mut c_void,
    ) -> i32;
}

const fn four(code: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*code)
}

fn audio_property<T: Copy>(object: u32, selector: &[u8; 4], empty: T) -> Option<T> {
    let address = AudioAddress {
        selector: four(selector),
        scope: four(b"glob"),
        element: 0,
    };
    let mut value = empty;
    let mut size = std::mem::size_of::<T>() as u32;
    let status = unsafe {
        AudioObjectGetPropertyData(
            object,
            &address,
            0,
            std::ptr::null(),
            &mut size,
            (&mut value as *mut T).cast(),
        )
    };
    (status == 0).then_some(value)
}

/// The processes Core Audio knows (macOS 14 and later; none before).
fn audio_processes() -> Vec<u32> {
    let address = AudioAddress {
        selector: four(b"prs#"),
        scope: four(b"glob"),
        element: 0,
    };
    let mut size = 0u32;
    let system = 1;
    if unsafe { AudioObjectGetPropertyDataSize(system, &address, 0, std::ptr::null(), &mut size) }
        != 0
    {
        return Vec::new();
    }
    let mut ids = vec![0u32; size as usize / 4];
    let status = unsafe {
        AudioObjectGetPropertyData(
            system,
            &address,
            0,
            std::ptr::null(),
            &mut size,
            ids.as_mut_ptr().cast(),
        )
    };
    if status != 0 {
        return Vec::new();
    }
    ids.truncate(size as usize / 4);
    ids
}

fn path_of(pid: i32) -> String {
    let mut path = [0u8; 4096];
    let n = unsafe { proc_pidpath(pid, path.as_mut_ptr().cast(), 4096) };
    if n <= 0 {
        return String::new();
    }
    CStr::from_bytes_until_nul(&path)
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The call app whose microphone is open, by the name people know it by. Nemos itself (its
/// page, nemos-audio) never counts. Safari is left out: its microphone goes through WebKit's
/// shared process, which Nemos's own window uses too.
pub fn call_app() -> Option<String> {
    sound_users(b"piri").next()
}

/// Has this app its sound output open (#756)? Core Audio does not say whether it is silent.
pub fn plays(app: &str) -> bool {
    sound_users(b"piro").any(|name| name == app)
}

/// The call apps recording (`piri`) or playing (`piro`), Nemos left out.
fn sound_users(running: &'static [u8; 4]) -> impl Iterator<Item = String> {
    let own = std::env::current_exe().ok().and_then(|e| {
        e.ancestors()
            .find(|p| p.extension().is_some_and(|x| x == "app"))
            .map(|p| p.to_string_lossy().into_owned())
    });
    let me = std::process::id() as i32;
    audio_processes().into_iter().filter_map(move |object| {
        if audio_property(object, running, 0u32)? == 0 {
            return None;
        }
        let pid = audio_property(object, b"ppid", 0i32)?;
        let path = path_of(pid);
        if pid == me || own.as_deref().is_some_and(|o| path.starts_with(o)) {
            return None;
        }
        call_name(&path)
    })
}

/// Name of the call app a program path belongs to, or None for anything else.
fn call_name(path: &str) -> Option<String> {
    const APPS: [(&str, &str); 19] = [
        ("zoom.us", "Zoom"),
        ("Microsoft Teams", "Teams"),
        ("Microsoft Teams (work or school)", "Teams"),
        ("Microsoft Teams classic", "Teams"),
        ("Webex", "Webex"),
        ("Cisco Webex Meetings", "Webex"),
        ("Slack", "Slack"),
        ("Discord", "Discord"),
        ("WhatsApp", "WhatsApp"),
        ("Signal", "Signal"),
        ("Skype", "Skype"),
        ("Google Chrome", "Google Chrome"),
        ("Arc", "Arc"),
        ("Firefox", "Firefox"),
        ("Microsoft Edge", "Microsoft Edge"),
        ("Brave Browser", "Brave"),
        ("Vivaldi", "Vivaldi"),
        ("Opera", "Opera"),
        ("Dia", "Dia"),
    ];
    // FaceTime's calls run in this system daemon
    if path.ends_with("/avconferenced") {
        return Some("FaceTime".to_owned());
    }
    // the outermost app: a browser's or Electron app's helper lives inside it
    let app = path.split('/').find_map(|p| p.strip_suffix(".app"))?;
    APPS.iter()
        .find(|(bundle, _)| *bundle == app)
        .map(|(_, name)| (*name).to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn call_apps_are_known_by_their_bundle() {
        assert_eq!(
            call_name("/Applications/zoom.us.app/Contents/MacOS/zoom.us").as_deref(),
            Some("Zoom")
        );
        let chrome = "/Applications/Google Chrome.app/Contents/Frameworks/Google Chrome Framework.framework/Versions/131/Helpers/Google Chrome Helper.app/Contents/MacOS/Google Chrome Helper";
        assert_eq!(call_name(chrome).as_deref(), Some("Google Chrome"));
        assert_eq!(
            call_name("/usr/libexec/avconferenced").as_deref(),
            Some("FaceTime")
        );
        assert_eq!(
            call_name("/Applications/Music.app/Contents/MacOS/Music"),
            None
        );
        assert_eq!(call_name("/usr/local/bin/sox"), None);
    }

    #[test]
    fn the_processes_using_audio_can_be_read() {
        // on a build machine nothing may use the microphone: what matters is that nothing crashes
        let _ = call_app();
        assert!(!plays("Zoom"));
    }

    #[test]
    fn a_program_is_known_by_its_app() {
        assert_eq!(
            names_of("/applications/google chrome.app/contents/macos/google chrome"),
            ["google chrome"]
        );
        assert_eq!(
            names_of("/applications/visual studio code.app/contents/macos/electron"),
            ["visual studio code", "electron"]
        );
        assert_eq!(names_of("/usr/bin/top"), ["top"]);
    }

    #[test]
    fn long_texts_are_cut_between_characters() {
        let p = pieces(&"é😀".repeat(15));
        assert!(p
            .iter()
            .all(|x| x.len() <= 20 && String::from_utf16(x).is_ok()));
        assert_eq!(
            p.concat(),
            "é😀".repeat(15).encode_utf16().collect::<Vec<_>>()
        );
    }

    #[test]
    fn the_windows_can_be_listed() {
        // no window may be open on a build machine: what matters is that nothing crashes
        for h in windows().into_iter().take(5) {
            // one may close meanwhile: then it has left the list too
            let known = exists(h) && pid(h) != 0;
            assert!(known || !windows().contains(&h), "window {}", h.0);
        }
        let _ = (foreground(), mouse(), pressed(0x11), clicking());
    }
}
