// Nemos's windows: the main one, the small floating sphere shown while it is closed or minimised, and the
// Assistant's. The sphere's page (bubble.html) says what the user did through POST /api/bubble. While the sphere
// is all that shows, its page also listens and answers (voice.js), without any window taking the focus.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use nemos_core::wake_log::wake_log;
use serde_json::json;
use serde_json::Value;
use tauri::menu::{CheckMenuItem, Menu, MenuItem};
use tauri::webview::{DownloadEvent, NewWindowResponse, PermissionKind, PermissionResponse};
use tauri::{
    AppHandle, Manager, PhysicalPosition, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
    Window, WindowEvent, Wry,
};

/// The sphere's side, before the screen's scale.
const BUBBLE: f64 = 92.0;
/// While it listens or answers: one third smaller.
const VOICE_SPHERE: f64 = BUBBLE * 2.0 / 3.0;
/// The most the sphere's window grows to hold its caption.
const VOICE_MAX: (f64, f64) = (420.0, 560.0);
const ASSISTANT: (f64, f64) = (440.0, 640.0);
/// Files kept from the C# launcher: the sphere's place, and "hidden by the user".
const POSITION: &str = "bulle-position.txt";
const HIDDEN: &str = "bulle-masquee";
/// Same as wry's own, plus what keeps the page listening and speaking behind other windows.
const BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,CalculateNativeWinOcclusion --autoplay-policy=no-user-gesture-required --disable-background-timer-throttling --disable-renderer-backgrounding --disable-backgrounding-occluded-windows";

pub struct Host {
    port: u16,
    pub data: PathBuf,
    sphere_item: Mutex<Option<CheckMenuItem<Wry>>>,
    moved: AtomicBool,
    /// The sphere is at the top of the screen, in a spoken exchange.
    voice: AtomicBool,
}

impl Host {
    pub fn new(port: u16, data: PathBuf) -> Self {
        Self {
            port,
            data,
            sphere_item: Mutex::new(None),
            moved: AtomicBool::new(false),
            voice: AtomicBool::new(false),
        }
    }
    pub fn set_sphere_item(&self, item: CheckMenuItem<Wry>) {
        *self.sphere_item.lock().unwrap() = Some(item);
    }
}

pub fn port(app: &AppHandle) -> u16 {
    app.state::<Host>().port
}

pub fn log(app: &AppHandle, msg: &str) {
    wake_log(&app.state::<Host>().data, msg);
}

/// The menus and messages of the host exist in French and English: any other language gets English.
pub fn l(app: &AppHandle, fr: &str, en: &str) -> String {
    if french(&app.state::<Host>().data) {
        fr
    } else {
        en
    }
    .to_owned()
}

pub fn french(data: &Path) -> bool {
    let settings = std::fs::read_to_string(data.join("reglages.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok());
    settings
        .as_ref()
        .and_then(|s| s.get("language"))
        .and_then(Value::as_str)
        .is_none_or(|lang| lang == "fr")
}

fn page(app: &AppHandle, path: &str) -> Url {
    let port = app.state::<Host>().port;
    format!("http://127.0.0.1:{port}{path}")
        .parse()
        .expect("a local address")
}

pub(crate) fn builder<'a>(
    app: &'a AppHandle,
    label: &str,
    path: &str,
) -> WebviewWindowBuilder<'a, Wry, AppHandle> {
    let home = page(app, "/");
    let own = home.clone();
    let handle = app.clone();
    WebviewWindowBuilder::new(app, label, WebviewUrl::External(page(app, path)))
        .additional_browser_args(BROWSER_ARGS)
        // only Nemos's own page may use the microphone: nothing else is ever loaded in these windows
        .on_navigation(move |url| url.origin() == home.origin() || url.scheme() == "about")
        // WKWebView cancels every download without a handler; the default place is the Downloads folder
        .on_download(move |_, event| match event {
            DownloadEvent::Requested { url, .. } => url.origin() == own.origin(),
            _ => true,
        })
        .on_permission_request(|_, kind| match kind {
            PermissionKind::Microphone | PermissionKind::Notifications => PermissionResponse::Allow,
            _ => PermissionResponse::Default,
        })
        .on_new_window(move |url, _| {
            let app = handle.clone();
            match url.path() {
                _ if url.origin() != page(&app, "/").origin() => {
                    tauri::async_runtime::spawn(async move {
                        nemos_core::open_url::open_url(url.as_str()).await;
                    });
                }
                "/assistant.html" => open_assistant(&app),
                _ => show_main(&app),
            }
            NewWindowResponse::Deny
        })
}

pub fn build_main(app: &AppHandle, visible: bool) -> tauri::Result<()> {
    builder(app, "main", "/")
        .title("Nemos")
        .inner_size(1100.0, 780.0)
        .min_inner_size(720.0, 520.0)
        .visible(visible)
        // Tauri's own drop handler keeps dropped files from the page (attachments, audio import, #647)
        .disable_drag_drop_handler()
        // "Nemos · écoute": the taskbar shows it, and a busy Nemos is not minimised
        .on_document_title_changed(|w, title| {
            let _ = w.set_title(&title);
        })
        .build()?;
    Ok(())
}

pub fn build_bubble(app: &AppHandle) -> tauri::Result<()> {
    builder(app, "bubble", "/bubble.html")
        .title("Nemos")
        .inner_size(BUBBLE, BUBBLE)
        // without it, Windows widens any window to its own minimum
        .min_inner_size(VOICE_SPHERE, VOICE_SPHERE)
        .resizable(false)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focusable(false)
        .focused(false)
        .visible(false)
        .build()?
        // Windows widened it to its own minimum before the smaller one above applied
        .set_size(tauri::LogicalSize::new(BUBBLE, BUBBLE))?;
    Ok(())
}

pub fn show_main(app: &AppHandle) {
    let Some(w) = app.get_webview_window("main") else {
        return;
    };
    let _ = w.show();
    let _ = w.unminimize();
    crate::win::front(&w);
    let _ = w.set_focus();
    refresh(app);
}

pub fn on_window_event(window: &Window, event: &WindowEvent) {
    match (window.label(), event) {
        // closing keeps Nemos at hand: the sphere takes over, "Quitter Nemos" really quits
        ("main", WindowEvent::CloseRequested { api, .. }) => {
            api.prevent_close();
            let _ = window.hide();
            let app = window.app_handle().clone();
            std::thread::spawn(move || refresh(&app));
        }
        ("bubble" | "focus-timer" | "guide" | "caret", WindowEvent::CloseRequested { api, .. }) => {
            api.prevent_close()
        }
        ("focus-reminder", WindowEvent::CloseRequested { api, .. }) => {
            api.prevent_close();
            let app = window.app_handle().clone();
            std::thread::spawn(move || crate::focus::back(&app));
        }
        ("bubble", WindowEvent::Moved(_)) => {
            window.state::<Host>().moved.store(true, Ordering::Relaxed)
        }
        _ => {}
    }
}

// ---- the small sphere ----

pub fn bubble_enabled(app: &AppHandle) -> bool {
    !app.state::<Host>().data.join(HIDDEN).exists()
}

pub fn toggle_bubble(app: &AppHandle) {
    let flag = app.state::<Host>().data.join(HIDDEN);
    let on = flag.exists();
    let done = if on {
        std::fs::remove_file(&flag)
    } else {
        std::fs::write(&flag, "1")
    };
    if let Err(e) = done {
        log(app, &format!("Petite sphère : {e}"));
    }
    if let Some(item) = app.state::<Host>().sphere_item.lock().unwrap().as_ref() {
        let _ = item.set_checked(bubble_enabled(app));
    }
    let app = app.clone();
    std::thread::spawn(move || refresh(&app));
}

/// The screen at a point, in pixels: Tauri's own `monitor_from_point` counts in points on macOS and Linux.
pub fn monitor_at(app: &AppHandle, x: i32, y: i32) -> Option<tauri::Monitor> {
    app.available_monitors().ok()?.into_iter().find(|m| {
        let (p, s) = (m.position(), m.size());
        (p.x..p.x + s.width as i32).contains(&x) && (p.y..p.y + s.height as i32).contains(&y)
    })
}

/// Moves and sizes a window, in pixels. macOS works in points and would divide by the scale of the screen the
/// window is on, not of the one it goes to.
pub fn put(
    app: &AppHandle,
    w: &WebviewWindow,
    p: PhysicalPosition<i32>,
    size: Option<tauri::PhysicalSize<u32>>,
) -> tauri::Result<()> {
    let k = monitor_at(app, p.x, p.y).filter(|_| cfg!(target_os = "macos"));
    let Some(k) = k.map(|m| m.scale_factor()) else {
        if let Some(s) = size {
            w.set_size(s)?;
        }
        return w.set_position(p);
    };
    if let Some(s) = size {
        w.set_size(s.to_logical::<f64>(k))?;
    }
    w.set_position(p.to_logical::<f64>(k))
}

/// "x,y" of the file, kept inside a screen; the bottom right corner without one.
fn bubble_place(app: &AppHandle) -> Option<PhysicalPosition<i32>> {
    let saved = std::fs::read_to_string(app.state::<Host>().data.join(POSITION))
        .ok()
        .and_then(|s| {
            let (x, y) = s.trim().split_once(',')?;
            Some((x.parse::<i32>().ok()?, y.parse::<i32>().ok()?))
        });
    let half = (BUBBLE / 2.0) as i32;
    let monitor = saved
        .and_then(|(x, y)| monitor_at(app, x + half, y + half))
        .or_else(|| app.primary_monitor().ok().flatten())?;
    let area = monitor.work_area();
    let size = (BUBBLE * monitor.scale_factor()) as i32;
    Some(clamp(
        saved,
        size,
        (area.position.x, area.position.y),
        (area.size.width as i32, area.size.height as i32),
    ))
}

fn clamp(
    saved: Option<(i32, i32)>,
    size: i32,
    at: (i32, i32),
    area: (i32, i32),
) -> PhysicalPosition<i32> {
    let (right, bottom) = (at.0 + area.0 - size, at.1 + area.1 - size);
    let (x, y) = saved.unwrap_or((right - 24, bottom - 24));
    PhysicalPosition::new(x.min(right).max(at.0), y.min(bottom).max(at.1))
}

fn main_shown(app: &AppHandle) -> bool {
    app.get_webview_window("main")
        .is_some_and(|w| w.is_visible().unwrap_or(true) && !w.is_minimized().unwrap_or(false))
}

/// Nemos is down to its small sphere: the talking shortcuts are answered there, and no window opens.
pub fn reduced(app: &AppHandle) -> bool {
    app.get_webview_window("bubble").is_some() && bubble_enabled(app) && !main_shown(app)
}

/// What the keys and the captures mean for the sphere's page. It ignores what does not concern it.
pub fn tell_voice(app: &AppHandle, event: &str) {
    if let Some(w) = app.get_webview_window("bubble") {
        let _ = w.eval(format!("window.voiceEvent && voiceEvent('{event}')"));
    }
}

/// The top centre of a screen's work area, for a window of `w` x `h` before the scale.
fn voice_rect(
    at: (i32, i32),
    area: (i32, i32),
    k: f64,
    (w, h): (f64, f64),
) -> (PhysicalPosition<i32>, tauri::PhysicalSize<u32>) {
    let margin = (8.0 * k) as i32;
    let side = |v: f64, max: f64, room: i32| ((v.clamp(VOICE_SPHERE, max) * k) as i32).min(room);
    let w = side(w, VOICE_MAX.0, area.0);
    let h = side(h, VOICE_MAX.1, area.1 - margin);
    (
        PhysicalPosition::new(at.0 + (area.0 - w) / 2, at.1 + margin),
        tauri::PhysicalSize::new(w as u32, h as u32),
    )
}

/// The sphere's page asks for its window while it listens or answers: smaller, at the top centre of the
/// screen it is on. A null size gives it its place and size back. The place the user chose is never written.
fn voice(app: &AppHandle, w: f64, h: f64) {
    let Some(bubble) = app.get_webview_window("bubble") else {
        return;
    };
    let host = app.state::<Host>();
    if w <= 0.0 || h <= 0.0 {
        if !host.voice.load(Ordering::SeqCst) {
            return;
        }
        if let Some(p) = bubble_place(app) {
            let k = monitor_at(app, p.x, p.y).map_or(1.0, |m| m.scale_factor());
            let side = (BUBBLE * k) as u32;
            let _ = put(app, &bubble, p, Some(tauri::PhysicalSize::new(side, side)));
        }
        // GTK refuses to resize a window that cannot be resized
        let _ = bubble.set_resizable(cfg!(target_os = "linux"));
        host.moved.store(false, Ordering::SeqCst);
        host.voice.store(false, Ordering::SeqCst);
        nemos_core::turns::broadcast_value(&json!({ "action": "voice-end" }));
        return;
    }
    let Some(p) = bubble_place(app) else {
        return;
    };
    let half = (BUBBLE / 2.0) as i32;
    let Some(m) = monitor_at(app, p.x + half, p.y + half) else {
        return;
    };
    if !host.voice.load(Ordering::SeqCst) {
        // a place just dragged to, not saved yet
        if host.moved.swap(false, Ordering::SeqCst) {
            save_bubble_place(app, &bubble);
        }
        host.voice.store(true, Ordering::SeqCst);
        // the main page lets go of the microphone
        nemos_core::turns::broadcast_value(&json!({ "action": "voice-start" }));
    }
    let area = m.work_area();
    let (at, size) = voice_rect(
        (area.position.x, area.position.y),
        (area.size.width as i32, area.size.height as i32),
        m.scale_factor(),
        (w, h),
    );
    let _ = bubble.set_resizable(true);
    let _ = put(app, &bubble, at, Some(size));
    let _ = bubble.show();
    crate::win::keep_on_top(&bubble);
}

fn save_bubble_place(app: &AppHandle, bubble: &WebviewWindow) {
    if let Ok(p) = bubble.outer_position() {
        let file = app.state::<Host>().data.join(POSITION);
        let _ = std::fs::write(file, format!("{},{}", p.x, p.y));
    }
}

/// Shows or hides the sphere from the state of the main window. Never on the main thread: it waits for its answers.
fn refresh(app: &AppHandle) {
    let (Some(main), Some(bubble)) = (
        app.get_webview_window("main"),
        app.get_webview_window("bubble"),
    ) else {
        return;
    };
    let shown = main.is_visible().unwrap_or(true) && !main.is_minimized().unwrap_or(false);
    if app.state::<Host>().voice.load(Ordering::SeqCst) {
        // Nemos was opened, or the sphere turned off: the exchange ends there
        if shown || !bubble_enabled(app) {
            tell_voice(app, "stop");
        } else {
            crate::win::keep_on_top(&bubble);
        }
        return;
    }
    let dictating = crate::hotkeys::dictating();
    let fullscreen = crate::win::foreground_is_fullscreen(app);
    let want = bubble_enabled(app) && (!shown || dictating) && !fullscreen;
    let visible = bubble.is_visible().unwrap_or(false);
    if want {
        let _ = bubble.eval(format!(
            "window.setBubble && setBubble({dictating}, {})",
            crate::recorder::active()
        ));
    }
    if want && !visible {
        if let Some(p) = bubble_place(app) {
            let _ = put(app, &bubble, p, None);
        }
        let _ = bubble.show();
    } else if !want && visible {
        let _ = bubble.hide();
    }
    if want {
        crate::win::keep_on_top(&bubble);
    }
    let host = app.state::<Host>();
    if visible && host.moved.swap(false, Ordering::SeqCst) && !host.voice.load(Ordering::SeqCst) {
        save_bubble_place(app, &bubble);
    }
}

pub fn watch(app: &AppHandle) {
    // a second Nemos started by the user asks this one to show itself (main.rs `already_running`)
    let first = app.clone();
    std::thread::spawn(move || {
        let mut hotkeys = nemos_core::turns::subscribe();
        loop {
            match hotkeys.blocking_recv() {
                Ok(msg) if msg.contains("\"action\":\"show\"") => show_main(&first),
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                _ => {}
            }
        }
    });
    let app = app.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(400));
        crate::win::watch(&app);
        refresh(&app);
    });
}

fn bubble_menu(app: &AppHandle) -> tauri::Result<()> {
    let Some(w) = app.get_webview_window("bubble") else {
        return Ok(());
    };
    let item = |id: &str, fr, en| MenuItem::with_id(app, id, l(app, fr, en), true, None::<&str>);
    let menu = Menu::with_items(
        app,
        &[
            &item("open", "Ouvrir Nemos", "Open Nemos")?,
            &item(
                "assistant",
                "Assistant sur la fenêtre (Ctrl + clic)",
                "Assistant on the window (Ctrl + click)",
            )?,
            &item(
                "sphere",
                "Masquer la petite sphère",
                "Hide the small sphere",
            )?,
            &item("quit", "Quitter Nemos", "Quit Nemos")?,
        ],
    )?;
    w.popup_menu(&menu)
}

// ---- drawn over the other windows (panel.html): the guide's circle, the Focus timer and its reminder ----

type Place = (PhysicalPosition<i32>, tauri::PhysicalSize<u32>);

pub fn build_panel(app: &AppHandle, label: &str) -> tauri::Result<WebviewWindow> {
    builder(app, label, "/panel.html")
        .title("Nemos")
        .min_inner_size(10.0, 10.0)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focusable(label == "focus-reminder")
        .focused(false)
        .visible(false)
        .build()
}

/// Shows a panel, or updates it: called again and again, since the page may still be loading the first time.
/// Never on the main thread.
fn panel(app: &AppHandle, label: &str, place: Place, state: &Value) -> tauri::Result<()> {
    let known = app.get_webview_window(label);
    let w = match known.clone() {
        Some(w) => w,
        None => build_panel(app, label)?,
    };
    if !w.is_visible()? || label == "guide" {
        put(app, &w, place.0, Some(place.1))?;
    }
    w.eval(format!("window.showPanel && showPanel({state})"))?;
    if known.is_none() {
        // clicks go through the circle: the user really clicks the button
        w.set_ignore_cursor_events(label == "guide")?;
    }
    if !w.is_visible()? {
        w.show()?;
        if label == "focus-reminder" {
            crate::win::front(&w);
        }
    }
    crate::win::keep_on_top(&w);
    Ok(())
}

fn draw(app: &AppHandle, label: &str, place: Place, state: Value) {
    if let Err(e) = panel(app, label, place, &state) {
        log(app, &format!("Panneau {label} : {e}"));
    }
}

pub fn close_panel(app: &AppHandle, label: &str) {
    if let Some(w) = app.get_webview_window(label) {
        let _ = w.destroy();
    }
}

/// Circles a control (left, top, width, height on the screen) with what to do under it.
pub fn circle(app: &AppHandle, r: (i32, i32, i32, i32), text: &str) {
    let (x, y) = (r.0 + r.2 / 2, r.1 + r.3 / 2);
    let Some(m) = monitor_at(app, x, y) else {
        return;
    };
    let at = *m.position();
    let state = json!({ "kind": "guide", "x": r.0 - at.x, "y": r.1 - at.y, "w": r.2, "h": r.3, "text": text });
    draw(app, "guide", (at, *m.size()), state);
}

/// The Focus timer, on the left of the sphere's place.
pub fn focus_timer(app: &AppHandle, s: &Value) {
    let Some(sphere) = bubble_place(app) else {
        return;
    };
    let k = monitor_at(app, sphere.x, sphere.y).map_or(1.0, |m| m.scale_factor());
    let (w, h) = ((340.0 * k) as i32, (104.0 * k) as i32);
    let left = sphere.x - w - (10.0 * k) as i32;
    let at = PhysicalPosition::new(
        if left < 0 && sphere.x >= 0 {
            sphere.x + ((BUBBLE + 10.0) * k) as i32
        } else {
            left
        },
        sphere.y - (6.0 * k) as i32,
    );
    let current = s["current"].as_i64().unwrap_or(-1);
    let total = s["steps"].as_array().map_or(0, Vec::len);
    let head = if current < 0 {
        l(app, "Bravo, tout est fait", "Well done, everything is done")
    } else {
        let n = current + 1;
        l(
            app,
            &format!("Étape {n} sur {total}"),
            &format!("Step {n} of {total}"),
        )
    };
    let state = json!({
        "kind": "timer", "startedAt": s["startedAt"], "endsAt": s["endsAt"], "current": current,
        "texts": {
            "head": head, "step": focus_step(app, s), "left": "",
            "done": l(app, "Étape faite", "Step done"),
            "stop": l(app, "Terminer la session", "End the session"),
            "again": l(app, "Clique encore pour terminer", "Click again to finish"),
        },
    });
    draw(
        app,
        "focus-timer",
        (at, tauri::PhysicalSize::new(w as u32, h as u32)),
        state,
    );
    // the reminder keeps up too, in case its page was still loading
    if let Some(w) = app.get_webview_window("focus-reminder") {
        let last = REMINDER.lock().unwrap().clone();
        let _ = w.eval(format!("window.showPanel && showPanel({last})"));
    }
}

static REMINDER: Mutex<Value> = Mutex::new(Value::Null);

fn focus_step(app: &AppHandle, s: &Value) -> String {
    let i = s["current"].as_u64().map_or(usize::MAX, |i| i as usize);
    match s["steps"].get(i).and_then(|x| x["text"].as_str()) {
        Some(t) => t.to_owned(),
        None => l(app, "Toutes les étapes sont faites", "All steps are done"),
    }
}

/// Covers the screen of a distracting window. `browser`: it stays open, the user changes tab.
pub fn focus_reminder(app: &AppHandle, r: crate::win::RECT, s: &Value, browser: bool) {
    let step = focus_step(app, s);
    let state = json!({
        "kind": "reminder", "startedAt": s["startedAt"], "endsAt": s["endsAt"],
        "texts": {
            "intro": l(app, "Petite pause dans ta distraction. Tu avais décidé de travailler sur :", "A short break from your distraction. You decided to work on:"),
            "task": s["task"],
            "current": l(app, &format!("Étape en cours : {step}"), &format!("Current step: {step}")),
            "left": l(app, " restantes", " left"),
            "back": l(app, "Retourner à ma tâche", "Back to my task"),
            "need": l(app, "J'en ai besoin 5 minutes", "I need it for 5 minutes"),
            "note": if browser {
                l(app, "Le navigateur reste ouvert : change d'onglet pour reprendre.", "The browser stays open: switch tabs to get back to work.")
            } else {
                l(app, "Cette fenêtre sera réduite, rien n'est fermé.", "This window will be minimised, nothing is closed.")
            },
        },
    });
    *REMINDER.lock().unwrap() = state.clone();
    let size = tauri::PhysicalSize::new((r.right - r.left) as u32, (r.bottom - r.top) as u32);
    draw(
        app,
        "focus-reminder",
        (PhysicalPosition::new(r.left, r.top), size),
        state,
    );
}

// ---- the Assistant's window (#251) ----

/// To the left of the sphere and above it, inside the screen.
fn assistant_place(app: &AppHandle) -> Option<PhysicalPosition<i32>> {
    let sphere = bubble_place(app)?;
    let monitor = monitor_at(app, sphere.x, sphere.y)?;
    let k = monitor.scale_factor();
    let (w, h) = ((ASSISTANT.0 * k) as i32, (ASSISTANT.1 * k) as i32);
    let area = monitor.work_area();
    let (left, top) = (area.position.x, area.position.y);
    Some(PhysicalPosition::new(
        (sphere.x - w - (16.0 * k) as i32)
            .min(left + area.size.width as i32 - w)
            .max(left),
        (sphere.y - h + (106.0 * k) as i32)
            .min(top + area.size.height as i32 - h)
            .max(top),
    ))
}

/// Opens the Assistant's window, or brings it back with its conversation. The main window steps aside:
/// the two are never on screen together (#441).
pub fn open_assistant(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        if let Err(e) = open_assistant_now(&app) {
            log(&app, &format!("Assistant : ouverture impossible ({e})"));
        }
    });
}

fn open_assistant_now(app: &AppHandle) -> tauri::Result<()> {
    if let Some(main) = app.get_webview_window("main") {
        if main.is_visible()? && !main.is_minimized()? {
            main.minimize()?;
        }
    }
    let w: WebviewWindow = match app.get_webview_window("assistant") {
        Some(w) => w,
        None => builder(app, "assistant", "/assistant.html")
            .title("Assistant Nemos")
            .inner_size(ASSISTANT.0, ASSISTANT.1)
            .visible(false)
            .build()?,
    };
    if let Some(p) = assistant_place(app) {
        put(app, &w, p, None)?;
    }
    w.show()?;
    w.unminimize()?;
    crate::win::front(&w);
    w.set_focus()
}

/// Ctrl + click on the sphere, or asked by the page: reads the window the user is on, then opens the chat.
pub fn start_assistant(app: &AppHandle) {
    crate::screen::grab_for_assistant(app);
}

/// The server's commands that are about windows (the others belong to the recorder).
pub fn command(app: &AppHandle, cmd: &str, msg: &Value) {
    match cmd {
        "open" => {
            if let Some(w) = app.get_webview_window("assistant") {
                let _ = w.hide();
            }
            show_main(app);
        }
        "assistant" => start_assistant(app),
        "assistant-restore" => open_assistant(app),
        "voice" => {
            let side = |k: &str| msg.get(k).and_then(Value::as_f64).unwrap_or(0.0);
            voice(app, side("w"), side("h"));
        }
        "voice-look" => crate::screen::grab_for_voice(app),
        "print" => {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.print();
            }
        }
        "bubble-drag" | "focus-drag" => {
            let label = if cmd == "focus-drag" {
                "focus-timer"
            } else {
                "bubble"
            };
            if let Some(w) = app.get_webview_window(label) {
                let _ = w.start_dragging();
            }
        }
        "bubble-menu" => {
            let _ = bubble_menu(app);
        }
        "call-close" | "call-notes" => crate::calls::command(app, cmd),
        _ => crate::hotkeys::command(app, cmd, msg),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sphere_stays_on_the_screen() {
        let place = |saved| {
            let p = clamp(saved, 92, (0, 0), (1920, 1040));
            (p.x, p.y)
        };
        assert_eq!(place(None), (1804, 924));
        assert_eq!(place(Some((100, 200))), (100, 200));
        // saved on a screen that is gone
        assert_eq!(place(Some((5000, -300))), (1828, 0));
    }

    #[test]
    fn the_listening_sphere_sits_at_the_top_centre_of_its_screen() {
        // a second screen on the right, at 150 %
        let (p, s) = voice_rect((1920, 0), (2560, 1400), 1.5, (400.0, 300.0));
        assert_eq!((p.x, p.y, s.width, s.height), (2900, 12, 600, 450));
        // never larger than allowed, nor than the screen
        let (_, s) = voice_rect((0, 0), (300, 200), 1.0, (9000.0, 9000.0));
        assert_eq!((s.width, s.height), (300, 192));
    }
}
