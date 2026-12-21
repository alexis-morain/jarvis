// The small sphere next to the text cursor of the app being dictated into: it listens, writes, or says what
// went wrong. It never takes the focus, and clicks go through it except on an error.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use jarvis_core::turns;
use serde_json::json;
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::{hotkeys, ui, win};

const SIZE: f64 = 34.0;
const ERROR_WIDTH: f64 = 360.0;
/// Kept from the C# launcher: "hidden by the user".
const HIDDEN: &str = "sphere-curseur-masquee";

#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    Hidden,
    Hold,
    Continuous,
    Transcribing,
    /// "ai" or "mic".
    Error(&'static str),
}
use State::*;

static STATE: Mutex<(State, Option<Instant>)> = Mutex::new((Hidden, None));
static LEVEL: Mutex<f64> = Mutex::new(0.0);
/// The cursor found by UI Automation, in which window and when.
static FOUND: Mutex<Option<(isize, RECT, Instant)>> = Mutex::new(None);

pub fn enabled(app: &AppHandle) -> bool {
    !app.state::<ui::Host>().data.join(HIDDEN).exists()
}

pub fn toggle(app: &AppHandle) {
    let flag = app.state::<ui::Host>().data.join(HIDDEN);
    let done = if flag.exists() {
        std::fs::remove_file(&flag)
    } else {
        set(Hidden);
        std::fs::write(&flag, "1")
    };
    if let Err(e) = done {
        ui::log(app, &format!("Sphère près du curseur : {e}"));
    }
}

fn set(s: State) {
    *STATE.lock().unwrap() = (s, Some(Instant::now()));
}

fn state() -> (State, Duration) {
    let (s, since) = *STATE.lock().unwrap();
    (s, since.map_or(Duration::ZERO, |t| t.elapsed()))
}

pub fn begin(app: &AppHandle, continuous: bool) {
    if !enabled(app) {
        return;
    }
    *FOUND.lock().unwrap() = None;
    set(if continuous { Continuous } else { Hold });
    run(app);
}

/// The keys are released: the text is on its way.
pub fn release() {
    if matches!(state().0, Hold | Continuous) {
        set(Transcribing);
    }
}

pub fn done() {
    if !matches!(state().0, Error(_)) {
        set(Hidden);
    }
}

pub fn fail(app: &AppHandle, kind: &str) {
    if enabled(app) {
        set(Error(if kind == "mic" { "mic" } else { "ai" }));
        run(app);
    }
}

/// A click on the error: Jarvis opens, on the AI's settings when they are the cause.
pub fn clicked(app: &AppHandle) {
    let (Error(kind), _) = state() else { return };
    set(Hidden);
    if kind == "ai" {
        turns::broadcast("open-ai-settings");
    }
    ui::show_main(app);
}

pub fn level(v: f64) {
    *LEVEL.lock().unwrap() = v;
}

/// What the state becomes with time: an answer that never comes must not leave the sphere on screen.
fn aged(s: State, age: Duration, dictating: bool) -> State {
    let secs = age.as_secs_f64();
    match s {
        Hold | Continuous if !dictating && secs > 0.6 => Transcribing,
        Transcribing if secs > 30.0 => Hidden,
        Error(_) if secs > 8.0 => Hidden,
        s => s,
    }
}

/// Follows the cursor on its own thread, for as long as there is something to show.
fn run(app: &AppHandle) {
    static RUNNING: AtomicBool = AtomicBool::new(false);
    if RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    look_with_uia();
    let app = app.clone();
    std::thread::spawn(move || {
        let mut at: Option<(f64, f64)> = None;
        loop {
            let (before, age) = state();
            let s = aged(before, age, hotkeys::dictating());
            if s != before && state().0 == before {
                set(s);
            }
            if s == Hidden {
                if let Some(w) = app.get_webview_window("caret") {
                    let _ = w.hide();
                }
                RUNNING.store(false, Ordering::SeqCst);
                // begun again in between: this thread goes on
                if state().0 == Hidden || RUNNING.swap(true, Ordering::SeqCst) {
                    return;
                }
                continue;
            }
            if let Err(e) = show(&app, s, &mut at) {
                ui::log(&app, &format!("Sphère près du curseur : {e}"));
                set(Hidden);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    });
}

fn show(app: &AppHandle, s: State, at: &mut Option<(f64, f64)>) -> tauri::Result<()> {
    let mut mouse = POINT::default();
    let _ = unsafe { GetCursorPos(&mut mouse) };
    let caret = win::app_window(win::foreground()).and_then(caret);
    let (x, y) = caret.map_or((mouse.x, mouse.y), |c| (c.left, c.top));
    let Some(m) = app.monitor_from_point(x as f64, y as f64)? else {
        return Ok(());
    };
    let k = m.scale_factor();
    let error = matches!(s, Error(_));
    let size = PhysicalSize::new(
        (if error { ERROR_WIDTH } else { SIZE } * k) as i32,
        (SIZE * k) as i32,
    );
    let area = m.work_area();
    let goal = place(
        caret,
        (mouse.x, mouse.y),
        (size.width, size.height),
        RECT {
            left: area.position.x,
            top: area.position.y,
            right: area.position.x + area.size.width as i32,
            bottom: area.position.y + area.size.height as i32,
        },
        k,
    );
    let goal = (goal.0 as f64, goal.1 as f64);
    let w = match app.get_webview_window("caret") {
        Some(w) => w,
        None => ui::build_panel(app, "caret")?,
    };
    let shown = w.is_visible()?;
    // glides, unless it just appears
    let next = match *at {
        Some((x, y)) if shown => (x + (goal.0 - x) * 0.55, y + (goal.1 - y) * 0.55),
        _ => goal,
    };
    *at = Some(next);
    w.set_size(PhysicalSize::new(size.width as u32, size.height as u32))?;
    w.set_position(PhysicalPosition::new(
        next.0.round() as i32,
        next.1.round() as i32,
    ))?;
    w.set_ignore_cursor_events(!error)?;
    let (name, text) = match s {
        Hold => ("hold", String::new()),
        Continuous => ("continuous", String::new()),
        Error("mic") => (
            "error",
            ui::l(
                app,
                "Micro indisponible : clique pour ouvrir Jarvis",
                "Mic unavailable: click to open Jarvis",
            ),
        ),
        Error(_) => (
            "error",
            ui::l(
                app,
                "Dictée impossible : clique pour régler l'IA",
                "Dictation failed: click for AI settings",
            ),
        ),
        _ => ("transcribing", String::new()),
    };
    let level = std::mem::take(&mut *LEVEL.lock().unwrap());
    let state = json!({ "kind": "caret", "state": name, "level": level, "text": text });
    w.eval(format!("window.showPanel && showPanel({state})"))?;
    if !shown {
        w.show()?;
    }
    win::keep_on_top(w.hwnd()?);
    Ok(())
}

/// Right of the text cursor, or below the mouse; on the other side when the screen ends there.
fn place(
    caret: Option<RECT>,
    mouse: (i32, i32),
    (w, h): (i32, i32),
    area: RECT,
    k: f64,
) -> (i32, i32) {
    let px = |v: f64| (v * k) as i32;
    let (mut x, mut y) = match caret {
        Some(c) => (c.right + px(6.0), c.top + (c.bottom - c.top - h) / 2),
        None => (mouse.0 + px(16.0), mouse.1 + px(18.0)),
    };
    if x + w > area.right {
        x = caret.map_or(mouse.0 - px(8.0), |c| c.left - px(6.0)) - w;
    }
    if y + h > area.bottom {
        y = caret.map_or(mouse.1, |c| c.top) - h;
    }
    (
        x.min(area.right - w).max(area.left),
        y.min(area.bottom - h).max(area.top),
    )
}

/// The cursor Windows knows, else the one UI Automation found (browsers, Word…).
fn caret(h: HWND) -> Option<RECT> {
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
    FOUND
        .lock()
        .unwrap()
        .filter(|(w, _, at)| *w == h.0 as isize && at.elapsed() < Duration::from_secs(2))
        .map(|(_, r, _)| r)
}

/// On a thread of its own: an app that does not answer blocks it, not the sphere.
fn look_with_uia() {
    static LOOKING: AtomicBool = AtomicBool::new(false);
    if LOOKING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let uia: windows::core::Result<IUIAutomation> =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER);
            while let (Ok(uia), true) = (&uia, state().0 != Hidden) {
                if let Some(h) = win::app_window(win::foreground()) {
                    let found = query(uia, win::pid(h));
                    *FOUND.lock().unwrap() = found.map(|r| (h.0 as isize, r, Instant::now()));
                }
                std::thread::sleep(Duration::from_millis(250));
            }
        }
        LOOKING.store(false, Ordering::SeqCst);
    });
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
        CoTaskMemFree(Some(list as _));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stays_next_to_the_cursor_and_on_the_screen() {
        let area = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        };
        let caret = |x: i32, y: i32| {
            Some(RECT {
                left: x,
                top: y,
                right: x,
                bottom: y + 20,
            })
        };
        let at = |c| place(c, (500, 500), (34, 34), area, 1.0);
        assert_eq!(at(caret(100, 100)), (106, 93));
        assert_eq!(at(caret(1910, 100)), (1870, 93));
        assert_eq!(at(None), (516, 518));
    }

    #[test]
    fn never_stays_when_nothing_answers() {
        let s = Duration::from_secs;
        assert_eq!(aged(Hold, s(5), true), Hold);
        assert_eq!(aged(Hold, s(1), false), Transcribing);
        assert_eq!(aged(Transcribing, s(31), false), Hidden);
        assert_eq!(aged(Error("ai"), s(9), false), Hidden);
    }
}
