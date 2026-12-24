// What macOS and Linux share behind win.rs's functions; mac.rs and linux.rs hold what each system does its own way.

use std::collections::HashSet;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tauri::{AppHandle, WebviewWindow};

use crate::actions::PrintError;
use crate::screen::TEXT_MAX;
use crate::{ui, win};

use crate::win::El;

/// A window of any app, by its number; 0 is none.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Win(pub isize);

/// On the screen, in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[allow(clippy::upper_case_acronyms)]
pub struct RECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

pub fn id(h: Win) -> isize {
    h.0
}

pub fn from_id(id: isize) -> Win {
    Win(id)
}

/// The app window the user is on: not Nemos's.
pub fn app_window(h: Win) -> Option<Win> {
    (h.0 != 0 && win::is_app(h) && win::pid(h) != std::process::id()).then_some(h)
}

static LAST: AtomicIsize = AtomicIsize::new(0);

/// The window in front, or the last one used before Nemos.
pub fn target() -> Option<Win> {
    app_window(win::foreground()).or_else(|| {
        let h = Win(LAST.load(Ordering::Relaxed));
        win::exists(h).then_some(h)
    })
}

/// Every 400 ms: remembers the last app window.
pub fn watch(app: &AppHandle) {
    if !win::sees_windows() && !win::look_now(app) {
        return;
    }
    if let Some(h) = app_window(win::foreground()) {
        LAST.store(h.0, Ordering::Relaxed);
    }
}

pub fn find_app_window(proc: &str) -> Option<Win> {
    let is = |h: &Win| win::names(*h).iter().any(|n| n == proc);
    target().filter(is).or_else(|| {
        win::windows()
            .into_iter()
            .filter(|h| app_window(*h).is_some())
            .find(is)
    })
}

/// Menus are part of the app's own controls here.
pub fn popups(_h: Win) -> Vec<Win> {
    Vec::new()
}

pub fn front(w: &WebviewWindow) {
    let _ = w.set_focus();
}

pub fn is_front(w: &WebviewWindow) -> bool {
    w.is_focused().unwrap_or(false)
}

/// The panels are created on top and stay there.
pub fn keep_on_top(_w: &WebviewWindow) {}

/// Only Windows has a Start menu to hide.
pub fn mask_key() {}

/// The whole screen a window is on; the main one when nobody knows.
pub fn monitor_rect(app: &AppHandle, h: Win) -> RECT {
    let center = win::rect(h).map(|r| ((r.left + r.right) / 2, (r.top + r.bottom) / 2));
    center
        .and_then(|(x, y)| ui::monitor_at(app, x, y))
        .or_else(|| app.primary_monitor().ok().flatten())
        .map(|m| {
            let (p, s) = (m.position(), m.size());
            RECT {
                left: p.x,
                top: p.y,
                right: p.x + s.width as i32,
                bottom: p.y + s.height as i32,
            }
        })
        .unwrap_or_default()
}

pub fn foreground_is_fullscreen(app: &AppHandle) -> bool {
    if !win::sees_windows() {
        return false;
    }
    let Some((h, r)) = app_window(win::foreground()).and_then(|h| Some((h, win::rect(h)?))) else {
        return false;
    };
    let s = monitor_rect(app, h);
    r.left <= s.left && r.top <= s.top && r.right >= s.right && r.bottom >= s.bottom
}

/// Prints one copy with CUPS, which both systems have.
pub fn print(file: &str, printer: &str) -> Result<(), PrintError> {
    let run = |cmd: &str, args: &[&str]| {
        Command::new(cmd)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    };
    if !printer.is_empty() && !run("lpstat", &["-p", printer]) {
        return Err(PrintError::Printer);
    }
    let on: &[&str] = if printer.is_empty() {
        &[]
    } else {
        &["-d", printer]
    };
    if run("lp", &[on, &["--", file]].concat()) {
        Ok(())
    } else {
        Err(PrintError::App)
    }
}

// ---- the controls of a window (#525) ----

/// What a control is right now.
#[derive(Default)]
pub struct Look {
    /// None: not something to click or fill.
    pub kind: Option<&'static str>,
    pub enabled: bool,
    pub password: bool,
    pub read_only: bool,
}

pub struct Ui;

impl Ui {
    pub fn new() -> Result<Self, String> {
        Ok(Self)
    }

    /// Everything on screen in the window, password fields left out, until `each` says false.
    fn walk(&self, h: Win, each: &mut dyn FnMut(&El, &Look) -> bool) {
        // an app that answers slowly must not hold the order past its time
        let until = Instant::now() + Duration::from_secs(8);
        let mut left = 4000;
        let mut todo: Vec<(El, usize)> = win::roots(h).into_iter().rev().map(|e| (e, 0)).collect();
        while let Some((el, depth)) = todo.pop() {
            left -= 1;
            if left == 0 || Instant::now() > until {
                return;
            }
            let Some(look) = win::look(&el).filter(|l| !l.password) else {
                continue;
            };
            if !each(&el, &look) {
                return;
            }
            // what is inside a field is not another control
            if depth < 60 && !matches!(look.kind, Some("edit" | "document" | "combo")) {
                let inside = win::children(&el).into_iter().rev();
                todo.extend(inside.map(|e| (e, depth + 1)));
            }
        }
    }

    /// The controls of a window that can be used now, with their kinds, until `each` says false.
    pub fn controls(&self, h: Win, each: &mut dyn FnMut(El, &'static str) -> bool) {
        self.walk(h, &mut |el, look| match look.kind {
            Some(kind) if look.enabled => each(el.clone(), kind),
            _ => true,
        });
    }

    /// Its kind, while it can be used.
    pub fn kind_now(&self, el: &El) -> Option<&'static str> {
        let look = win::look(el)?;
        look.kind.filter(|_| look.enabled && !look.password)
    }

    pub fn is_password(&self, el: &El) -> bool {
        // unknown counts as a password
        win::look(el).is_none_or(|l| l.password)
    }

    /// The field the user is in holds a password, or nobody can say.
    pub fn password_focused(&self) -> bool {
        let focused = win::focused();
        focused.is_empty() || focused.iter().any(|el| self.is_password(el))
    }

    /// A field that only shows something.
    pub fn read_only(&self, el: &El) -> bool {
        win::look(el).is_some_and(|l| l.read_only)
    }

    /// The label a person would use.
    pub fn name_of(&self, el: &El) -> String {
        let name = win::name(el);
        let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
        name.chars().take(120).collect()
    }

    /// None when it cannot be filled.
    pub fn fill(&self, el: &El, text: &str) -> Option<Result<(), String>> {
        if self.read_only(el) {
            return None;
        }
        win::fill(el, text)
    }

    /// None when the element offers no way to be clicked.
    pub fn click(&self, el: &El) -> Option<Result<(), String>> {
        win::click(el)
    }

    /// Where it is on the screen; empty when it is gone.
    pub fn rect(&self, el: &El) -> RECT {
        win::el_rect(el).unwrap_or_default()
    }

    pub fn text(&self, _app: &AppHandle, h: Win) -> Result<String, String> {
        let (mut out, mut seen) = (String::new(), HashSet::new());
        self.walk(h, &mut |el, look| {
            for t in win::said(el, look) {
                let t = t.trim();
                if !t.is_empty() && seen.insert(t.to_owned()) {
                    out += t;
                    out.push('\n');
                }
            }
            out.len() < TEXT_MAX * 2
        });
        Ok(out)
    }

    /// The text selected where the user is.
    pub fn selection(&self) -> Option<String> {
        let el = win::focused().into_iter().next()?;
        if self.is_password(&el) {
            return None;
        }
        win::selection(&el).filter(|t| !t.trim().is_empty())
    }

    pub fn caret(&self, h: Win) -> Option<RECT> {
        win::caret_in(h)
    }
}

/// The text of the window into `d`.
pub fn read_into(app: &AppHandle, h: Win, d: &mut Value) -> Result<(), String> {
    win::prepare(false).map_err(|(_, en)| en.to_owned())?;
    let text = Ui.text(app, h)?;
    d["truncated"] = json!(text.chars().count() > TEXT_MAX);
    d["text"] = json!(text.chars().take(TEXT_MAX).collect::<String>());
    d["source"] = json!(if text.is_empty() { "" } else { "tree" });
    d["scroll"] = json!("none");
    Ok(())
}
