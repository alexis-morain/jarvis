// The Windows side of the host: which window the user is on, typing into it, reading and capturing it.

use std::collections::HashSet;
use std::ffi::c_void;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::time::{Duration, Instant};

use base64::Engine;
use image::codecs::jpeg::JpegEncoder;
use image::RgbImage;
use serde_json::{json, Value};
use tauri::{AppHandle, Manager};
use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, HWND, RECT};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
    GetMonitorInfoW, MonitorFromWindow, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER,
    DIB_RGB_COLORS, HDC, MONITORINFO, MONITOR_DEFAULTTONEAREST, SRCCOPY,
};
use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::ui;

/// Marks the keys Jarvis sends, so its own keyboard hook ignores them.
pub const MARKER: usize = 0x4A52_5653;

// ---- windows ----

pub fn foreground() -> HWND {
    unsafe { GetForegroundWindow() }
}

pub fn title(h: HWND) -> String {
    let mut b = [0u16; 256];
    let n = unsafe { GetWindowTextW(h, &mut b) };
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}

pub fn class(h: HWND) -> String {
    let mut b = [0u16; 128];
    let n = unsafe { GetClassNameW(h, &mut b) };
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}

pub fn pid(h: HWND) -> u32 {
    let mut p = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut p)) };
    p
}

/// The program of a window, without its path nor ".exe", in lower case. Empty when Windows refuses to say.
pub fn process(h: HWND) -> String {
    let mut b = [0u16; 1024];
    let mut n = b.len() as u32;
    let ok = unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid(h)) else {
            return String::new();
        };
        let r = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n);
        let _ = CloseHandle(p);
        r.is_ok()
    };
    if !ok {
        return String::new();
    }
    Path::new(&String::from_utf16_lossy(&b[..n as usize]))
        .file_stem()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

fn is_shell(h: HWND) -> bool {
    matches!(
        class(h).as_str(),
        "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "Windows.UI.Core.CoreWindow"
            | "NotifyIconOverflowWindow"
            | "TopLevelWindowForOverflowXamlIsland"
            | "XamlExplorerHostIslandWindow"
            | "ForegroundStaging"
            | "MultitaskingViewFrame"
            | "TaskSwitcherWnd"
            | "#32768"
    )
}

fn is_desktop(h: HWND) -> bool {
    matches!(class(h).as_str(), "Progman" | "WorkerW")
}

/// The class of the taskbar or of the desktop, which belong to the same program as the folder windows.
pub fn is_shell_frame(class: &str) -> bool {
    matches!(
        class,
        "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "Progman" | "WorkerW"
    )
}

fn is_ours(h: HWND) -> bool {
    pid(h) == std::process::id()
}

pub fn exists(h: HWND) -> bool {
    !h.is_invalid() && unsafe { IsWindow(Some(h)).as_bool() }
}

/// The app window the user is on: not the desktop, the taskbar nor Jarvis.
pub fn app_window(h: HWND) -> Option<HWND> {
    (!h.is_invalid() && !is_shell(h) && !is_desktop(h) && !is_ours(h)).then_some(h)
}

static LAST: AtomicIsize = AtomicIsize::new(0);

/// The window in front, or the last one used before Jarvis when Jarvis (or the desktop) is in front.
pub fn target() -> Option<HWND> {
    app_window(foreground()).or_else(|| {
        let h = HWND(LAST.load(Ordering::Relaxed) as *mut c_void);
        exists(h).then_some(h)
    })
}

/// A no-op key: it lets Jarvis take the foreground, and hides the Start menu opened by the Windows key.
pub fn mask_key() {
    send(&[
        key(0xE8, 0, KEYBD_EVENT_FLAGS(0)),
        key(0xE8, 0, KEYEVENTF_KEYUP),
    ]);
}

pub fn activate(h: HWND) {
    mask_key();
    unsafe {
        if IsIconic(h).as_bool() {
            let _ = ShowWindow(h, SW_RESTORE);
        }
        let _ = SetForegroundWindow(h);
    }
}

pub fn keep_on_top(h: HWND) {
    let flags = SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE;
    unsafe {
        let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
    }
}

pub fn minimize(h: HWND) {
    unsafe {
        let _ = ShowWindow(h, SW_MINIMIZE);
    }
}

/// The whole screen a window is on; empty when Windows does not say.
pub fn monitor_rect(h: HWND) -> RECT {
    let mut m = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        let _ = GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut m);
    }
    m.rcMonitor
}

pub fn foreground_is_fullscreen() -> bool {
    let h = foreground();
    let mut r = RECT::default();
    if app_window(h).is_none() || unsafe { GetWindowRect(h, &mut r) }.is_err() {
        return false;
    }
    let s = monitor_rect(h);
    r.left <= s.left && r.top <= s.top && r.right >= s.right && r.bottom >= s.bottom
}

/// Without the invisible borders of Windows 10 and 11.
fn visible_rect(h: HWND) -> Option<RECT> {
    let mut r = RECT::default();
    unsafe {
        DwmGetWindowAttribute(
            h,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut r as *mut RECT as *mut c_void,
            size_of::<RECT>() as u32,
        )
        .or_else(|_| GetWindowRect(h, &mut r))
        .ok()?;
    }
    Some(r)
}

/// `top` hides more than a sliver of `below`.
fn covers(top: RECT, below: RECT) -> bool {
    let w = top.right.min(below.right) - top.left.max(below.left);
    let h = top.bottom.min(below.bottom) - top.top.max(below.top);
    let area = ((below.right - below.left) as f64 * (below.bottom - below.top) as f64).max(1.0);
    w > 0 && h > 0 && w as f64 * h as f64 / area > 0.03
}

/// A capture tool covers everything while selecting: Jarvis stays, so that it can be captured.
const CAPTURE_TOOLS: [&str; 9] = [
    "snippingtool",
    "screenclippinghost",
    "screensketch",
    "sharex",
    "greenshot",
    "lightshot",
    "snagit32",
    "snagiteditor",
    "flameshot",
];

static WAS_ACTIVE: AtomicBool = AtomicBool::new(false);

/// Every 400 ms: remembers the last app window, and minimises Jarvis once another window covers it.
pub fn watch(app: &AppHandle) {
    let fg = foreground();
    if let Some(h) = app_window(fg) {
        LAST.store(h.0 as isize, Ordering::Relaxed);
    }
    let Some(h) = app.get_webview_window("main").and_then(|w| w.hwnd().ok()) else {
        return;
    };
    if unsafe { !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() } {
        WAS_ACTIVE.store(false, Ordering::Relaxed);
        return;
    }
    if fg == h {
        WAS_ACTIVE.store(true, Ordering::Relaxed);
        return;
    }
    // "·" in the title: listening, thinking or speaking
    if !WAS_ACTIVE.load(Ordering::Relaxed) || title(h).contains('·') {
        return;
    }
    let Some(top) = app_window(fg) else { return };
    if CAPTURE_TOOLS.contains(&process(top).as_str()) {
        return;
    }
    if let (Some(a), Some(b)) = (visible_rect(top), visible_rect(h)) {
        if covers(a, b) {
            unsafe {
                let _ = ShowWindow(h, SW_SHOWMINNOACTIVE);
            }
            WAS_ACTIVE.store(false, Ordering::Relaxed);
        }
    }
}

// ---- typing ----

fn key(vk: u16, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: MARKER,
            },
        },
    }
}

fn send(inputs: &[INPUT]) {
    unsafe { SendInput(inputs, size_of::<INPUT>() as i32) };
}

pub fn pressed(vk: u32) -> bool {
    unsafe { GetAsyncKeyState(vk as i32) as u16 & 0x8000 != 0 }
}

/// The keys of a combination, pressed together. Arrows, page, home and end are "extended" keys.
pub fn press(combo: &[u16]) {
    let one = |vk: u16, up: KEYBD_EVENT_FLAGS| {
        let extended = (0x21..=0x28).contains(&vk);
        key(
            vk,
            0,
            if extended {
                up | KEYEVENTF_EXTENDEDKEY
            } else {
                up
            },
        )
    };
    let down = combo.iter().map(|k| one(*k, KEYBD_EVENT_FLAGS(0)));
    let up = combo.iter().rev().map(|k| one(*k, KEYEVENTF_KEYUP));
    send(&down.chain(up).collect::<Vec<_>>());
}

pub fn release_modifiers() {
    send(&[0x10, 0x11, 0x12, 0x5B, 0x5C].map(|k| key(k, 0, KEYEVENTF_KEYUP)));
}

/// Simulated keystrokes rather than a paste: the clipboard is left untouched. Stops, and says false, once `go_on` does.
pub fn type_text(text: &str, go_on: impl Fn() -> bool) -> bool {
    type_keys(text, false, go_on)
}

/// Same, with Shift + Enter for a line break: a chat app never sends the message, the user does.
pub fn type_draft(text: &str, go_on: impl Fn() -> bool) -> bool {
    type_keys(text, true, go_on)
}

fn type_keys(text: &str, shift_enter: bool, go_on: impl Fn() -> bool) -> bool {
    let mut keys = Vec::new();
    for unit in text.encode_utf16().filter(|u| *u != u16::from(b'\r')) {
        if unit == u16::from(b'\n') {
            if shift_enter {
                keys.push(key(0x10, 0, KEYBD_EVENT_FLAGS(0)));
            }
            keys.push(key(0x0D, 0, KEYBD_EVENT_FLAGS(0)));
            keys.push(key(0x0D, 0, KEYEVENTF_KEYUP));
            if shift_enter {
                keys.push(key(0x10, 0, KEYEVENTF_KEYUP));
            }
        } else {
            keys.push(key(0, unit, KEYEVENTF_UNICODE));
            keys.push(key(0, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
        }
    }
    for batch in keys.chunks(100) {
        if !go_on() {
            return false;
        }
        send(batch);
        std::thread::sleep(Duration::from_millis(5));
    }
    true
}

// ---- captures ----

/// A bitmap of w x h filled by `draw(bitmap, screen)`, as RGB.
fn grab(w: i32, h: i32, draw: impl Fn(HDC, HDC) -> bool) -> Option<RgbImage> {
    unsafe {
        let screen = GetDC(None);
        let mem = CreateCompatibleDC(Some(screen));
        let bmp = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(mem, bmp.into());
        let drawn = draw(mem, screen);
        // GetDIBits wants the bitmap out of the device context
        SelectObject(mem, old);
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // from the top line down
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut px = vec![0u8; w as usize * h as usize * 4];
        let lines = GetDIBits(
            mem,
            bmp,
            0,
            h as u32,
            Some(px.as_mut_ptr() as *mut c_void),
            &mut info,
            DIB_RGB_COLORS,
        );
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);
        if !drawn || lines == 0 {
            return None;
        }
        let rgb = px
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| [p[2], p[1], p[0]])
            .collect();
        RgbImage::from_raw(w as u32, h as u32, rgb)
    }
}

fn capture(h: HWND) -> Option<RgbImage> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(h, &mut r).ok()? };
    let (w, ht) = (r.right - r.left, r.bottom - r.top);
    if w < 20 || ht < 20 {
        return None;
    }
    // 2 = PW_RENDERFULLCONTENT: the window itself, even partly covered
    grab(w, ht, |mem, _| unsafe {
        PrintWindow(h, mem, PRINT_WINDOW_FLAGS(2)).as_bool()
    })
    .filter(|b| !looks_blank(b))
    // some apps draw nothing there: what is on screen instead
    .or_else(|| {
        grab(w, ht, |mem, screen| unsafe {
            BitBlt(mem, 0, 0, w, ht, Some(screen), r.left, r.top, SRCCOPY).is_ok()
        })
    })
}

fn looks_blank(b: &RgbImage) -> bool {
    (1..8).all(|x| {
        (1..8).all(|y| {
            let p = b.get_pixel(b.width() * x / 8, b.height() * y / 8);
            p.0.iter().all(|c| *c < 6)
        })
    })
}

fn encode(b: &RgbImage, max_side: u32, quality: u8) -> String {
    let k = (max_side as f64 / b.width().max(b.height()) as f64).min(1.0);
    let size = |n: u32| ((n as f64 * k) as u32).max(1);
    let filter = image::imageops::FilterType::Triangle;
    let small = image::imageops::resize(b, size(b.width()), size(b.height()), filter);
    let mut out = Vec::new();
    // writing to memory cannot fail
    let _ = JpegEncoder::new_with_quality(&mut out, quality).encode_image(&small);
    base64::engine::general_purpose::STANDARD.encode(out)
}

/// The window of a question about the screen (`/api/screen/result`).
pub fn screenshot(app: &AppHandle, id: &str, target: Option<HWND>) -> Value {
    let fail = |fr: &str, en: &str| json!({ "id": id, "error": ui::l(app, fr, en) });
    let Some(h) = target.filter(|h| exists(*h)) else {
        return fail(
            "Je ne sais pas encore quelle fenêtre regarder : clique sur la fenêtre à me montrer, puis redemande-moi.",
            "I don't know which window to look at yet: click the window to show me, then ask again.",
        );
    };
    if unsafe { IsIconic(h).as_bool() || !IsWindowVisible(h).as_bool() } {
        return fail(
            "Cette fenêtre est réduite : affiche-la, puis redemande-moi.",
            "This window is minimised: bring it back, then ask again.",
        );
    }
    if let Some(e) = blocked(app, h) {
        return json!({ "id": id, "error": e });
    }
    match capture(h) {
        Some(b) => {
            json!({ "id": id, "image": encode(&b, 1600, 80), "title": title(h), "app": process(h) })
        }
        None => fail("La capture d'écran a échoué.", "The screenshot failed."),
    }
}

/// Programs and titles Jarvis never reads.
const BLOCKED_PROCESSES: [&str; 24] = [
    "keepass",
    "keepassxc",
    "1password",
    "bitwarden",
    "lastpass",
    "dashlane",
    "enpass",
    "nordpass",
    "roboform",
    "keeper",
    "consent",
    "credentialuibroker",
    "logonui",
    "lockapp",
    "securityhealthsystray",
    "secpol",
    "mmc",
    "regedit",
    "taskmgr",
    "cmd",
    "powershell",
    "pwsh",
    "windowsterminal",
    "wt",
];
const BLOCKED_TITLES: [&str; 13] = [
    "mot de passe",
    "password",
    "contrôle de compte",
    "user account control",
    "banque",
    "bank",
    "paypal",
    "carte bancaire",
    "credit card",
    "sécurité windows",
    "windows security",
    "gestionnaire d'identification",
    "credential manager",
];

pub fn blocked(app: &AppHandle, h: HWND) -> Option<String> {
    if BLOCKED_PROCESSES.contains(&process(h).as_str()) {
        return Some(ui::l(
            app,
            "Refusé : Jarvis ne lit ni n'écrit dans cette fenêtre (application sensible).",
            "Refused: Jarvis never reads or types in this window (sensitive app).",
        ));
    }
    let t = title(h).to_lowercase();
    BLOCKED_TITLES.iter().any(|b| t.contains(b)).then(|| {
        ui::l(
            app,
            "Refusé : cette fenêtre semble sensible (mot de passe, banque, sécurité).",
            "Refused: this window looks sensitive (password, bank, security).",
        )
    })
}

// ---- the Assistant (#251): the window's picture and its whole text ----

const TEXT_MAX: usize = 40_000;
const TREE_MAX: usize = 3000;
const MAX_SCREENS: usize = 8;
const MAX_SCROLL_PX: u32 = 20_000;

static GRABBING: AtomicBool = AtomicBool::new(false);

pub fn grab_for_assistant(app: &AppHandle) {
    if GRABBING.swap(true, Ordering::SeqCst) {
        return;
    }
    // now: opening the chat changes the window in front. An HWND cannot cross threads, its number can.
    let target = target().map(|h| h.0 as isize);
    let app = app.clone();
    std::thread::spawn(move || {
        let start = Instant::now();
        let shot = read_window(&app, target.map(|h| HWND(h as *mut c_void)));
        let failed = shot.get("error").is_some();
        crate::hotkeys::post(&app, "/api/assistant/context", &shot);
        ui::log(
            &app,
            &format!(
                "Assistant : capture en {} ms{}",
                start.elapsed().as_millis(),
                if failed { " (échec)" } else { "" }
            ),
        );
        GRABBING.store(false, Ordering::SeqCst);
        ui::open_assistant(&app);
    });
}

fn read_window(app: &AppHandle, target: Option<HWND>) -> Value {
    let fail = |fr: &str, en: &str| json!({ "error": ui::l(app, fr, en) });
    let Some(h) = target.filter(|h| exists(*h)) else {
        return fail(
            "Je ne sais pas encore quelle fenêtre regarder : clique dans la fenêtre à me montrer, puis refais Ctrl + clic sur la sphère.",
            "I don't know which window to look at yet: click in the window to show me, then Ctrl + click the sphere again.",
        );
    };
    if let Some(e) = blocked(app, h) {
        return json!({ "error": e });
    }
    if unsafe { IsIconic(h).as_bool() } {
        return fail(
            "Cette fenêtre est réduite : affiche-la, puis refais Ctrl + clic sur la sphère.",
            "This window is minimised: bring it back, then Ctrl + click the sphere again.",
        );
    }
    let mut d = json!({
        "hwnd": (h.0 as isize).to_string(), "title": title(h), "app": process(h),
        "text": "", "source": "", "truncated": false,
    });
    if let Some(b) = capture(h) {
        d["image"] = json!(encode(&b, 1600, 80));
    }
    let read = with_automation(|uia| {
        let root = unsafe { uia.ElementFromHandle(h)? };
        let (text, source) = read_text(app, uia, &root);
        d["truncated"] = json!(text.chars().count() > TEXT_MAX);
        d["text"] = json!(text.chars().take(TEXT_MAX).collect::<String>());
        d["source"] = json!(source);
        // little or no text (a picture, an app without accessibility): successive captures while scrolling
        if source != "document" && text.trim().chars().count() < 1500 {
            scroll_frames(uia, &root, h, &mut d)?;
        }
        Ok(())
    });
    if let Err(e) = read {
        ui::log(
            app,
            &format!("Assistant : lecture du texte impossible ({e})"),
        );
    }
    d
}

fn with_automation<T>(
    f: impl FnOnce(&IUIAutomation) -> windows::core::Result<T>,
) -> windows::core::Result<T> {
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let r = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
            .and_then(|uia: IUIAutomation| f(&uia));
        CoUninitialize();
        r
    }
}

fn area(el: &IUIAutomationElement) -> i64 {
    unsafe { el.CurrentBoundingRectangle() }
        .map(|r| (r.right - r.left) as i64 * (r.bottom - r.top) as i64)
        .unwrap_or(0)
}

/// The elements of a window that offer a pattern, at most 60.
fn having(
    uia: &IUIAutomation,
    root: &IUIAutomationElement,
    property: UIA_PROPERTY_ID,
) -> Vec<IUIAutomationElement> {
    let find = || unsafe {
        let wanted = uia.CreatePropertyCondition(property, &VARIANT::from(true))?;
        let all = root.FindAll(TreeScope_Subtree, &wanted)?;
        (0..all.Length()?.min(60))
            .map(|i| all.GetElement(i))
            .collect::<windows::core::Result<Vec<_>>>()
    };
    find().unwrap_or_default()
}

pub fn is_password(el: &IUIAutomationElement) -> bool {
    // unknown counts as a password
    unsafe { el.CurrentIsPassword() }.map_or(true, |b| b.as_bool())
}

/// The largest document of the window in full, scrolled out parts included, then the rest of the window.
pub fn read_text(
    app: &AppHandle,
    uia: &IUIAutomation,
    root: &IUIAutomationElement,
) -> (String, &'static str) {
    let doc = having(uia, root, UIA_IsTextPatternAvailablePropertyId)
        .into_iter()
        .filter(|el| !is_password(el))
        .max_by_key(area)
        .and_then(|el| unsafe {
            let p: IUIAutomationTextPattern = el.GetCurrentPatternAs(UIA_TextPatternId).ok()?;
            let t = p.DocumentRange().ok()?.GetText(TEXT_MAX as i32 + 1).ok()?;
            let t = t.to_string();
            (t.trim().chars().count() >= 200).then_some((el, t))
        });
    let (skip, mut text) = match doc {
        Some((el, t)) => (Some(el), t),
        None => (None, String::new()),
    };
    let mut source = if skip.is_some() { "document" } else { "" };
    if text.chars().count() < TEXT_MAX {
        let mut w = Walk {
            uia,
            skip,
            out: String::new(),
            seen: HashSet::new(),
            count: 0,
        };
        if let Ok(walker) = unsafe { uia.ControlViewWalker() } {
            w.visit(&walker, root, 0);
        }
        if !w.out.is_empty() {
            if source.is_empty() {
                source = "tree";
            } else {
                let head = ui::l(
                    app,
                    "Autres éléments de la fenêtre",
                    "Other parts of the window",
                );
                text += &format!("\n\n— {head} —\n");
            }
            text += &w.out;
        }
    }
    (text, source)
}

struct Walk<'a> {
    uia: &'a IUIAutomation,
    skip: Option<IUIAutomationElement>,
    out: String,
    seen: HashSet<String>,
    count: usize,
}

impl Walk<'_> {
    fn visit(&mut self, walker: &IUIAutomationTreeWalker, el: &IUIAutomationElement, depth: usize) {
        if depth > 30 || self.count > TREE_MAX || self.out.len() > TEXT_MAX * 2 {
            return;
        }
        self.count += 1;
        unsafe {
            if let Some(s) = &self.skip {
                if self.uia.CompareElements(el, s).is_ok_and(|b| b.as_bool()) {
                    return;
                }
            }
            if is_password(el) {
                return;
            }
            let clean = |b: windows::core::Result<windows::core::BSTR>| {
                b.map(|s| s.to_string().trim().to_owned())
                    .unwrap_or_default()
            };
            let mut t = clean(el.CurrentName());
            if let Ok(p) = el.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) {
                let v = clean(p.CurrentValue());
                if !v.is_empty() && v != t {
                    t = if t.is_empty() {
                        v
                    } else {
                        format!("{t} : {v}")
                    };
                }
            }
            if !t.is_empty() && t.len() < 4000 && self.seen.insert(t.clone()) {
                self.out += &t;
                self.out.push('\n');
            }
            // the last child has no next one: windows-rs turns that null into an error
            let mut child = walker.GetFirstChildElement(el).ok();
            while let Some(c) = child {
                self.visit(walker, &c, depth + 1);
                child = walker.GetNextSiblingElement(&c).ok();
            }
        }
    }
}

/// Successive captures while scrolling through UI Automation (no key, no focus change); the scroll is put back.
fn scroll_frames(
    uia: &IUIAutomation,
    root: &IUIAutomationElement,
    h: HWND,
    d: &mut Value,
) -> windows::core::Result<()> {
    let pane = having(uia, root, UIA_IsScrollPatternAvailablePropertyId)
        .into_iter()
        .filter_map(|el| unsafe {
            let p: IUIAutomationScrollPattern = el.GetCurrentPatternAs(UIA_ScrollPatternId).ok()?;
            let scrolls = p.CurrentVerticallyScrollable().ok()?.as_bool()
                && p.CurrentVerticalViewSize().ok()? < 100.0;
            scrolls.then(|| (area(&el), p))
        })
        .max_by_key(|(a, _)| *a);
    let Some((_, pane)) = pane else {
        d["scroll"] = json!("none");
        return Ok(());
    };
    let start = unsafe { pane.CurrentVerticalScrollPercent()? };
    let (mut frames, mut stop, mut px) = (Vec::new(), "cap", 0);
    let mut previous: Option<Vec<u8>> = None;
    let settle = || std::thread::sleep(Duration::from_millis(400));
    unsafe {
        pane.SetScrollPercent(UIA_ScrollPatternNoScroll, 0.0)?;
        settle();
        for _ in 0..MAX_SCREENS {
            let Some(b) = capture(h) else { break };
            // a coarse print of the picture: the same twice in a row means the scroll did nothing
            let print = image::imageops::thumbnail(&b, 24, 24).into_raw();
            if previous.as_ref() == Some(&print) {
                stop = "same";
                break;
            }
            previous = Some(print);
            frames.push(encode(&b, 1280, 70));
            px += b.height();
            if pane.CurrentVerticalScrollPercent().unwrap_or(100.0) >= 99.5 {
                stop = "end";
                break;
            }
            if px >= MAX_SCROLL_PX
                || pane
                    .Scroll(ScrollAmount_NoAmount, ScrollAmount_LargeIncrement)
                    .is_err()
            {
                break;
            }
            settle();
        }
        let back = pane.SetScrollPercent(UIA_ScrollPatternNoScroll, start);
        d["restored"] = json!(back.is_ok());
    }
    d["frames"] = json!(frames);
    d["scroll"] = json!(stop);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_covers_another_past_a_sliver() {
        let r = |left, top, right, bottom| RECT {
            left,
            top,
            right,
            bottom,
        };
        let below = r(0, 0, 1000, 1000);
        assert!(covers(r(500, 500, 1500, 1500), below));
        assert!(!covers(r(990, 0, 1500, 1000), below));
        assert!(!covers(r(1000, 0, 1500, 1000), below));
    }

    #[test]
    fn a_black_capture_is_blank() {
        let mut b = RgbImage::new(80, 80);
        assert!(looks_blank(&b));
        b.put_pixel(40, 40, image::Rgb([200, 200, 200]));
        assert!(!looks_blank(&b));
    }
}
