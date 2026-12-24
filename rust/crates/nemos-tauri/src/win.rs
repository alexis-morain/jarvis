// The Windows side of the host: which window the user is on, typing into it, reading and capturing it.

use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::time::Duration;

use image::RgbImage;
use serde_json::{json, Value};
use tauri::{AppHandle, Manager, WebviewWindow};
use windows::core::{w, Interface, BOOL, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HGLOBAL, HWND, LPARAM, POINT, WPARAM};
pub use windows::Win32::Foundation::{HWND as Win, RECT};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::{
    BitBlt, ClientToScreen, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject,
    GetDC, GetDIBits, GetMonitorInfoW, MonitorFromWindow, ReleaseDC, SelectObject, BITMAPINFO,
    BITMAPINFOHEADER, DIB_RGB_COLORS, HDC, MONITORINFO, MONITOR_DEFAULTTONEAREST, SRCCOPY,
};
use windows::Win32::Graphics::Printing::{ClosePrinter, OpenPrinterW, PRINTER_HANDLE};
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::{
    eCapture, eRender, AudioSessionStateActive, IAudioSessionControl2, IAudioSessionManager2,
    IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
};
use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED,
};
use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::actions::PrintError;
use crate::screen::{encode, looks_blank, TEXT_MAX};
use crate::ui;

/// Marks the keys Nemos sends, so its own keyboard hook ignores them.
pub const MARKER: usize = 0x4A52_5653;

// ---- windows ----

/// A window's number, which can cross threads.
pub fn id(h: HWND) -> isize {
    h.0 as isize
}

pub fn from_id(id: isize) -> HWND {
    HWND(id as *mut c_void)
}

/// The windows of the other apps can be told apart, and the mouse followed: always on Windows.
pub fn sees_windows() -> bool {
    true
}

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

/// The app window the user is on: not the desktop, the taskbar nor Nemos.
pub fn app_window(h: HWND) -> Option<HWND> {
    (!h.is_invalid() && !is_shell(h) && !is_desktop(h) && !is_ours(h)).then_some(h)
}

static LAST: AtomicIsize = AtomicIsize::new(0);

/// The window in front, or the last one used before Nemos when Nemos (or the desktop) is in front.
pub fn target() -> Option<HWND> {
    app_window(foreground()).or_else(|| {
        let h = HWND(LAST.load(Ordering::Relaxed) as *mut c_void);
        exists(h).then_some(h)
    })
}

/// A no-op key: it lets Nemos take the foreground, and hides the Start menu opened by the Windows key.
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

/// Brings one of Nemos's windows to the front.
pub fn front(w: &WebviewWindow) {
    if let Ok(h) = w.hwnd() {
        activate(h);
    }
}

/// One of Nemos's windows is in front.
pub fn is_front(w: &WebviewWindow) -> bool {
    w.hwnd().is_ok_and(|h| h == foreground())
}

pub fn keep_on_top(w: &WebviewWindow) {
    let Ok(h) = w.hwnd() else { return };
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
pub fn monitor_rect(_app: &AppHandle, h: HWND) -> RECT {
    let mut m = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        let _ = GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut m);
    }
    m.rcMonitor
}

/// Minimised, or not on screen.
pub fn hidden(h: HWND) -> bool {
    unsafe { IsIconic(h).as_bool() || !IsWindowVisible(h).as_bool() }
}

pub fn foreground_is_fullscreen(app: &AppHandle) -> bool {
    let h = foreground();
    let mut r = RECT::default();
    if app_window(h).is_none() || unsafe { GetWindowRect(h, &mut r) }.is_err() {
        return false;
    }
    let s = monitor_rect(app, h);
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

/// A capture tool covers everything while selecting: Nemos stays, so that it can be captured.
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

/// Every 400 ms: remembers the last app window, and minimises Nemos once another window covers it.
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
pub fn type_text(_app: &AppHandle, text: &str, go_on: impl Fn() -> bool) -> bool {
    type_keys(text, false, go_on)
}

/// Same, with Shift + Enter for a line break: a chat app never sends the message, the user does.
pub fn type_draft(_app: &AppHandle, text: &str, go_on: impl Fn() -> bool) -> bool {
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

pub fn capture(h: HWND) -> Option<RgbImage> {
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

// ---- the text of a window ----

const TREE_MAX: usize = 3000;
const MAX_SCREENS: usize = 8;
const MAX_SCROLL_PX: u32 = 20_000;

/// The text of the window into `d`, with captures while scrolling when there is little of it.
pub fn read_into(app: &AppHandle, h: HWND, d: &mut Value) -> Result<(), String> {
    let ui = Ui::new()?;
    let mut read = || -> windows::core::Result<()> {
        let root = unsafe { ui.0.ElementFromHandle(h)? };
        let (text, source) = read_text(app, &ui.0, &root);
        d["truncated"] = json!(text.chars().count() > TEXT_MAX);
        d["text"] = json!(text.chars().take(TEXT_MAX).collect::<String>());
        d["source"] = json!(source);
        // little or no text (a picture, an app without accessibility): successive captures while scrolling
        if source != "document" && text.trim().chars().count() < 1500 {
            scroll_frames(&ui.0, &root, h, d)?;
        }
        Ok(())
    };
    read().map_err(|e| e.message())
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

fn is_password(el: &IUIAutomationElement) -> bool {
    // unknown counts as a password
    unsafe { el.CurrentIsPassword() }.map_or(true, |b| b.as_bool())
}

/// The largest document of the window in full, scrolled out parts included, then the rest of the window.
fn read_text(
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

// ---- the controls of a window (#525) ----

/// What reads and uses the controls. One per thread.
pub struct Ui(IUIAutomation);
pub type El = IUIAutomationElement;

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

impl Ui {
    pub fn new() -> Result<Self, String> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
        }
        .map(Self)
        .map_err(|e| e.message())
    }

    /// The label a person would use: the name, else the label beside a field, else the tooltip.
    pub fn name_of(&self, el: &IUIAutomationElement) -> String {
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
            let is = |p, v: VARIANT| self.0.CreatePropertyCondition(p, &v);
            let mut kinds = is(UIA_ControlTypePropertyId, KINDS[0].0 .0.into())?;
            for (id, _) in &KINDS[1..] {
                kinds = self
                    .0
                    .CreateOrCondition(&kinds, &is(UIA_ControlTypePropertyId, id.0.into())?)?;
            }
            for (p, v) in [
                (UIA_IsOffscreenPropertyId, false),
                (UIA_IsEnabledPropertyId, true),
                (UIA_IsPasswordPropertyId, false),
            ] {
                kinds = self.0.CreateAndCondition(&kinds, &is(p, v.into())?)?;
            }
            Ok(kinds)
        }
    }

    /// The controls of a window that can be used now, with their kinds, until `each` says false.
    pub fn controls(&self, h: HWND, each: &mut dyn FnMut(El, &'static str) -> bool) {
        let found = self.usable().and_then(|usable| unsafe {
            self.0
                .ElementFromHandle(h)?
                .FindAll(TreeScope_Descendants, &usable)
        });
        let Ok(found) = found else { return };
        for i in 0..unsafe { found.Length() }.unwrap_or(0).min(3000) {
            let Ok(el) = (unsafe { found.GetElement(i) }) else {
                continue;
            };
            let Some(kind) = unsafe { el.CurrentControlType() }.ok().and_then(kind_of) else {
                continue;
            };
            if !each(el, kind) {
                return;
            }
        }
    }

    /// Its kind, while it can be used.
    pub fn kind_now(&self, el: &El) -> Option<&'static str> {
        unsafe {
            let usable = el.CurrentIsEnabled().is_ok_and(|b| b.as_bool())
                && el.CurrentIsOffscreen().is_ok_and(|b| !b.as_bool())
                && !is_password(el);
            el.CurrentControlType()
                .ok()
                .and_then(kind_of)
                .filter(|_| usable)
        }
    }

    pub fn is_password(&self, el: &El) -> bool {
        is_password(el)
    }

    /// The field the user is in holds a password, or nobody can say.
    pub fn password_focused(&self) -> bool {
        unsafe { self.0.GetFocusedElement() }.map_or(true, |el| is_password(&el))
    }

    /// A field that only shows something.
    pub fn read_only(&self, el: &El) -> bool {
        value_of(el).is_some_and(|(_, read_only)| read_only)
    }

    /// None when it cannot be filled.
    pub fn fill(&self, el: &El, text: &str) -> Option<Result<(), String>> {
        let (field, false) = value_of(el)? else {
            return None;
        };
        let done = unsafe { field.SetValue(&windows::core::BSTR::from(text)) };
        Some(done.map_err(|e| e.message()))
    }

    /// None when the element offers no way to be clicked.
    pub fn click(&self, el: &El) -> Option<Result<(), String>> {
        click(el).map(|r| r.map_err(|e| e.message()))
    }

    /// Where it is on the screen; empty when it is gone.
    pub fn rect(&self, el: &El) -> RECT {
        unsafe { el.CurrentBoundingRectangle() }.unwrap_or_default()
    }

    pub fn text(&self, app: &AppHandle, h: HWND) -> Result<String, String> {
        let root = unsafe { self.0.ElementFromHandle(h) }.map_err(|e| e.message())?;
        Ok(read_text(app, &self.0, &root).0)
    }

    /// The text selected where the user is: in their field, else in the page around it.
    pub fn selection(&self) -> Option<String> {
        unsafe {
            let walker = self.0.ControlViewWalker().ok()?;
            let mut el = self.0.GetFocusedElement().ok()?;
            for _ in 0..25 {
                if is_password(&el) {
                    return None;
                }
                if let Some(t) = selected(&el).filter(|t| !t.trim().is_empty()) {
                    return Some(t);
                }
                el = walker.GetParentElement(&el).ok()?;
            }
            None
        }
    }

    /// The text cursor of the focused field of that program.
    pub fn caret(&self, h: HWND) -> Option<RECT> {
        unsafe { query(&self.0, pid(h)) }
    }
}

unsafe fn selected(el: &IUIAutomationElement) -> Option<String> {
    let Ok(p) = el.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) else {
        return old_field(el.CurrentNativeWindowHandle().ok()?);
    };
    let ranges = p.GetSelection().ok()?;
    let parts = (0..ranges.Length().ok()?.min(100))
        .filter_map(|i| ranges.GetElement(i).ok()?.GetText(TEXT_MAX as i32 + 1).ok())
        .map(|t| t.to_string())
        .collect::<Vec<_>>();
    Some(parts.join("\n"))
}

/// The oldest text fields of Windows only give their selection by their own messages.
unsafe fn old_field(h: HWND) -> Option<String> {
    const GET_SELECTION: u32 = 0x00B0;
    if h.is_invalid() || !class(h).to_lowercase().contains("edit") {
        return None;
    }
    let ask = |msg, w, l| {
        let mut out = 0usize;
        let answer = Some(&mut out as *mut usize);
        let sent = SendMessageTimeoutW(h, msg, w, l, SMTO_ABORTIFHUNG, 500, answer);
        (sent.0 != 0).then_some(out)
    };
    let (mut from, mut to) = (0u32, 0u32);
    let at = |n: &mut u32| n as *mut u32 as usize;
    let (w, l) = (WPARAM(at(&mut from)), LPARAM(at(&mut to) as isize));
    ask(GET_SELECTION, w, l)?;
    if from >= to {
        return None;
    }
    let size = ask(WM_GETTEXTLENGTH, WPARAM(0), LPARAM(0))?.min(4_000_000) + 1;
    let mut all = vec![0u16; size];
    let read = ask(WM_GETTEXT, WPARAM(size), LPARAM(all.as_mut_ptr() as isize))?;
    let text = all.get(from as usize..(to as usize).min(read))?;
    Some(String::from_utf16_lossy(text))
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

unsafe fn query(uia: &IUIAutomation, pid: u32) -> Option<RECT> {
    let el = uia.GetFocusedElement().ok()?;
    if el.CurrentProcessId().ok()? as u32 != pid {
        return None;
    }
    let p: IUIAutomationTextPattern = el.GetCurrentPatternAs(UIA_TextPatternId).ok()?;
    let range = p.GetSelection().ok()?.GetElement(0).ok()?;
    let boxes = |r: &IUIAutomationTextRange| -> Option<Vec<RECT>> {
        let a = r.GetBoundingRectangles().ok()?;
        let mut list = std::ptr::null_mut();
        let n = uia.SafeArrayToRectNativeArray(a, &mut list);
        let _ = windows::Win32::System::Ole::SafeArrayDestroy(a);
        let n = n.ok()?;
        if list.is_null() {
            return Some(Vec::new());
        }
        let out = std::slice::from_raw_parts(list, n.max(0) as usize).to_vec();
        windows::Win32::System::Com::CoTaskMemFree(Some(list as _));
        Some(out)
    };
    let selected = boxes(&range)?;
    let r = match selected.last() {
        Some(r) => RECT {
            left: r.right,
            ..*r
        },
        None => {
            // an empty selection is a cursor: the box of the next character starts where it is
            range.ExpandToEnclosingUnit(TextUnit_Character).ok()?;
            let r = *boxes(&range)?.first()?;
            RECT { right: r.left, ..r }
        }
    };
    (1..400).contains(&(r.bottom - r.top)).then_some(r)
}

/// The text cursor Windows itself knows.
pub fn caret(h: HWND) -> Option<RECT> {
    let thread = unsafe { GetWindowThreadProcessId(h, None) };
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    if thread != 0
        && unsafe { GetGUIThreadInfo(thread, &mut info) }.is_ok()
        && !info.hwndCaret.is_invalid()
    {
        let r = info.rcCaret;
        let mut a = POINT {
            x: r.left,
            y: r.top,
        };
        let mut b = POINT {
            x: r.right,
            y: r.bottom,
        };
        let ok = unsafe {
            ClientToScreen(info.hwndCaret, &mut a).as_bool()
                && ClientToScreen(info.hwndCaret, &mut b).as_bool()
        };
        if ok && (1..400).contains(&(b.y - a.y)) {
            return Some(RECT {
                left: a.x,
                top: a.y,
                right: b.x,
                bottom: b.y,
            });
        }
    }
    None
}

pub fn mouse() -> (i32, i32) {
    let mut p = POINT::default();
    let _ = unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
}

/// The main button of the mouse is held.
pub fn clicking() -> bool {
    let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
    pressed(if swapped { 2 } else { 1 })
}

pub fn clipboard(_app: &AppHandle) -> String {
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
    text.unwrap_or_default()
}

/// Only for a system that refuses `prepare`: never Windows.
pub fn copy(_app: &AppHandle, _text: &str) {}

/// A message on its own, before any window of Nemos exists. Waits for the user to close it.
pub fn alert(title: &str, text: &str) {
    let flags = MB_OK | MB_ICONWARNING | MB_SETFOREGROUND;
    unsafe { MessageBoxW(None, &HSTRING::from(text), &HSTRING::from(title), flags) };
}

/// Nothing to ask for on Windows: Nemos may read and type at once.
pub fn prepare(_typing: bool) -> Result<(), (&'static str, &'static str)> {
    Ok(())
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
pub fn popups(h: HWND) -> Vec<HWND> {
    let program = pid(h);
    let mut found = visible_windows();
    found.retain(|w| {
        let c = class(*w);
        *w != h
            && pid(*w) == program
            && !is_shell_frame(&c)
            && (owner(*w) == Some(h)
                || c == "#32768"
                || c == "DropDown"
                || c.starts_with("Xaml_WindowedPopup")
                || c.contains("PopupWindowSiteBridge"))
    });
    found.truncate(6);
    found
}

pub fn find_app_window(proc: &str) -> Option<HWND> {
    if let Some(h) = target().filter(|h| process(*h) == proc) {
        return Some(h);
    }
    if proc == "explorer" {
        // its first window is the taskbar
        return unsafe { FindWindowW(w!("CabinetWClass"), None) }.ok();
    }
    visible_windows()
        .into_iter()
        .find(|h| owner(*h).is_none() && !title(*h).is_empty() && process(*h) == proc)
}

/// Every name the settings may know the window's app by; empty when Windows refuses to say.
pub fn names(h: HWND) -> Vec<String> {
    Some(process(h))
        .filter(|p| !p.is_empty())
        .into_iter()
        .collect()
}

/// Prints one copy, through the file's own "print" verb.
pub fn print(file: &str, printer: &str) -> Result<(), PrintError> {
    let file = HSTRING::from(file);
    if !printer.is_empty() {
        let mut p = PRINTER_HANDLE::default();
        unsafe {
            OpenPrinterW(&HSTRING::from(printer), &mut p, None).map_err(|_| PrintError::Printer)?;
            let _ = ClosePrinter(p);
        }
    }
    let args = HSTRING::from(format!("\"{printer}\""));
    let named = !printer.is_empty();
    // the shell wants a single-threaded apartment, this thread is not one
    let done = std::thread::scope(|s| {
        s.spawn(|| unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let (verb, with) = if named {
                (w!("printto"), PCWSTR(args.as_ptr()))
            } else {
                (w!("print"), PCWSTR::null())
            };
            ShellExecuteW(None, verb, &file, with, None, SW_HIDE).0 as isize
        })
        .join()
        .unwrap_or(0)
    });
    if done <= 32 {
        return Err(PrintError::App);
    }
    Ok(())
}

/// The processes using the sound right now, on any device: a call app may not use the default one.
/// Recording (`playing` false), or being heard: an open but silent output does not count, a page
/// that records a voice note often has one.
fn sound_pids(playing: bool) -> windows::core::Result<Vec<u32>> {
    let flow = if playing { eRender } else { eCapture };
    let mut pids = Vec::new();
    unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let devices = all.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)?;
        for i in 0..devices.GetCount()? {
            // a device unplugged in between must not hide the others
            let Ok(sessions) = devices
                .Item(i)
                .and_then(|d| d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None))
                .and_then(|m| m.GetSessionEnumerator())
            else {
                continue;
            };
            for j in 0..sessions.GetCount().unwrap_or(0) {
                let Ok(session) = sessions.GetSession(j) else {
                    continue;
                };
                if session.GetState().ok() != Some(AudioSessionStateActive) {
                    continue;
                }
                let silent = || {
                    session
                        .cast::<IAudioMeterInformation>()
                        .and_then(|m| m.GetPeakValue())
                        .is_ok_and(|peak| peak < 0.001)
                };
                if playing && silent() {
                    continue;
                }
                if let Ok(pid) = session
                    .cast::<IAudioSessionControl2>()
                    .and_then(|s| s.GetProcessId())
                {
                    pids.push(pid);
                }
            }
        }
    }
    Ok(pids)
}

/// Every process: its parent and its program, in lower case.
fn processes() -> HashMap<u32, (u32, String)> {
    let mut all = HashMap::new();
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return all;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(snapshot, &mut entry).is_ok();
        while more {
            let name = &entry.szExeFile;
            let len = name.iter().position(|c| *c == 0).unwrap_or(name.len());
            let name = String::from_utf16_lossy(&name[..len]).to_lowercase();
            all.insert(entry.th32ProcessID, (entry.th32ParentProcessID, name));
            more = Process32NextW(snapshot, &mut entry).is_ok();
        }
        let _ = CloseHandle(snapshot);
    }
    all
}

/// The call app among the processes recording. A WebView2 process (new Teams, WhatsApp, Nemos
/// itself) stands for the program that opened it; `me` never counts.
fn call_among(pids: &[u32], all: &HashMap<u32, (u32, String)>, me: u32) -> Option<String> {
    pids.iter().find_map(|&pid| app_of(pid, all, me))
}

fn app_of(mut pid: u32, all: &HashMap<u32, (u32, String)>, me: u32) -> Option<String> {
    // bounded: a reused process number could close the chain into a loop
    for _ in 0..8 {
        let (parent, name) = all.get(&pid)?;
        if pid == me {
            return None;
        }
        if name != "msedgewebview2.exe" {
            return call_name(name);
        }
        pid = *parent;
    }
    None
}

/// Name of the call app a program belongs to, or None for anything else.
fn call_name(exe: &str) -> Option<String> {
    let name = match exe.strip_suffix(".exe")? {
        "zoom" => "Zoom",
        "teams" | "ms-teams" | "ms-teams_modulehost" => "Teams",
        "webex" | "webexhost" | "ciscocollabhost" | "atmgr" => "Webex",
        "slack" => "Slack",
        "discord" | "discordptb" | "discordcanary" => "Discord",
        "whatsapp" | "whatsapp.root" => "WhatsApp",
        "signal" => "Signal",
        "skype" | "skypeapp" => "Skype",
        "chrome" => "Google Chrome",
        "arc" => "Arc",
        "firefox" => "Firefox",
        "msedge" => "Microsoft Edge",
        "brave" => "Brave",
        "vivaldi" => "Vivaldi",
        "opera" => "Opera",
        "dia" => "Dia",
        _ => return None,
    };
    Some(name.to_owned())
}

/// The call app whose microphone is open (#642). Nemos itself (its page, its recorder) never counts.
pub fn call_app() -> Option<String> {
    let pids = sound_users(false);
    if pids.is_empty() {
        return None;
    }
    call_among(&pids, &processes(), std::process::id())
}

/// Is this app heard right now (#756)?
pub fn plays(app: &str) -> bool {
    let pids = sound_users(true);
    let (all, me) = (processes(), std::process::id());
    pids.iter()
        .any(|&pid| app_of(pid, &all, me).as_deref() == Some(app))
}

fn sound_users(playing: bool) -> Vec<u32> {
    // the thread may already be in an apartment: only our own initialization is undone
    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let pids = sound_pids(playing).unwrap_or_default();
    if com.is_ok() {
        unsafe { CoUninitialize() };
    }
    pids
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
    fn call_apps_are_known_by_their_program() {
        assert_eq!(call_name("zoom.exe").as_deref(), Some("Zoom"));
        assert_eq!(call_name("ms-teams.exe").as_deref(), Some("Teams"));
        assert_eq!(call_name("teams.exe").as_deref(), Some("Teams"));
        assert_eq!(call_name("ciscocollabhost.exe").as_deref(), Some("Webex"));
        assert_eq!(call_name("msedge.exe").as_deref(), Some("Microsoft Edge"));
        assert_eq!(call_name("audacity.exe"), None);
        assert_eq!(call_name("msedgewebview2.exe"), None);
    }

    #[test]
    fn a_webview_stands_for_its_program_and_nemos_never_counts() {
        let all: HashMap<u32, (u32, String)> = [
            (10, 1, "nemos-desktop.exe"),
            (11, 10, "msedgewebview2.exe"),
            (12, 11, "msedgewebview2.exe"),
            (20, 1, "ms-teams.exe"),
            (21, 20, "msedgewebview2.exe"),
            // opened by Nemos at the user's request: still a call
            (30, 10, "zoom.exe"),
        ]
        .into_iter()
        .map(|(pid, parent, name)| (pid, (parent, name.to_owned())))
        .collect();
        assert_eq!(call_among(&[10, 12], &all, 10), None);
        assert_eq!(call_among(&[12, 21], &all, 10).as_deref(), Some("Teams"));
        assert_eq!(call_among(&[30], &all, 10).as_deref(), Some("Zoom"));
        assert_eq!(call_among(&[99], &all, 10), None);
    }

    /// A text field of Windows, never shown, which answers on its own thread.
    fn field(text: PCWSTR, style: i32, from: usize, to: isize) -> HWND {
        const SET_SELECTION: u32 = 0x00B1;
        let (tx, rx) = std::sync::mpsc::channel();
        let text = text.0 as usize;
        std::thread::spawn(move || unsafe {
            let h = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("EDIT"),
                PCWSTR(text as *const u16),
                WINDOW_STYLE(WS_POPUP.0 | style as u32),
                0,
                0,
                300,
                60,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            SendMessageW(h, SET_SELECTION, Some(WPARAM(from)), Some(LPARAM(to)));
            tx.send(id(h)).unwrap();
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        });
        from_id(rx.recv().unwrap())
    }

    #[test]
    fn only_the_selected_text_is_read_and_a_password_is_known() {
        let ui = Ui::new().unwrap();
        let read = |h| unsafe {
            let el = ui.0.ElementFromHandle(h).unwrap();
            (is_password(&el), selected(&el).unwrap_or_default())
        };
        let text = w!("Bonjour Léa, à jeudi");
        assert_eq!(read(field(text, 0, 8, 11)), (false, "Léa".to_owned()));
        assert_eq!(read(field(text, 0, 3, 3)).1, "");
        assert!(read(field(w!("secret"), ES_PASSWORD, 0, 6)).0);
    }

    #[test]
    fn the_sessions_recording_can_be_read() {
        // a build machine may have no microphone at all: what matters is that nothing crashes
        let _ = call_app();
        assert!(!plays("Zoom"));
    }
}
