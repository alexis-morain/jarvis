// Focus mode on the screen: the small timer next to the sphere, and the reminder over a distracting window.
// The session itself (steps, end, summary) is jarvis-core's focus.rs; this side reads it every second.

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tauri::AppHandle;

use crate::{ui, win};

/// Back from the reminder on a browser tab: the time to change tab before it comes again (#411).
const PARDON: Duration = Duration::from_secs(20);
const SNOOZE: Duration = Duration::from_secs(5 * 60);
/// The time for a minimised app to leave the front.
const GRACE: Duration = Duration::from_secs(4);

const BROWSERS: [&str; 33] = [
    "chrome",
    "msedge",
    "firefox",
    "brave",
    "opera",
    "opera_gx",
    "vivaldi",
    "chromium",
    "iexplore",
    "dia",
    "arc",
    "thebrowser",
    "librewolf",
    "waterfox",
    "floorp",
    "zen",
    "yandex",
    "browser",
    "whale",
    "thorium",
    "duckduckgo",
    "sidekick",
    "maxthon",
    // macOS and Linux
    "safari",
    "google chrome",
    "google-chrome",
    "microsoft edge",
    "microsoft-edge",
    "brave browser",
    "brave-browser",
    "firefox-esr",
    "firefox-bin",
    "epiphany",
];

#[derive(Clone, PartialEq)]
struct Spot {
    window: isize,
    title: String,
}

#[derive(Default)]
struct Watch {
    /// The reminder on screen: where, for which word of the list, over a browser.
    reminder: Option<(Spot, String, bool)>,
    /// One distraction per stay on a tab, however many reminders it takes.
    counted: Option<Spot>,
    pardon: Option<(Spot, Instant)>,
    snooze: Option<(String, Instant)>,
    grace: Option<Instant>,
}

static WATCH: Mutex<Option<Watch>> = Mutex::new(None);

/// The word of the list a title matches. " / X" is how X ends its titles: as written, unlike the names.
fn matched<'a>(title: &str, patterns: &'a [String]) -> Option<&'a String> {
    let lower = title.to_lowercase();
    patterns.iter().find(|p| {
        if p.starts_with(" / ") {
            title.contains(p.as_str())
        } else {
            lower.contains(&p.to_lowercase())
        }
    })
}

pub fn start(app: &AppHandle, data: PathBuf) {
    let app = app.clone();
    std::thread::spawn(move || {
        let mut on = false;
        loop {
            std::thread::sleep(Duration::from_secs(1));
            let state = jarvis_core::focus::public_state();
            if state["active"] == json!(true) {
                if !on {
                    on = true;
                    *WATCH.lock().unwrap() = Some(Watch::default());
                }
                ui::focus_timer(&app, &state);
                look(&app, &data, &state);
            } else if on {
                on = false;
                *WATCH.lock().unwrap() = None;
                ui::close_panel(&app, "focus-timer");
                ui::close_panel(&app, "focus-reminder");
                // the summary is waiting there
                ui::show_main(&app);
            }
        }
    });
}

fn look(app: &AppHandle, data: &std::path::Path, state: &Value) {
    let mut guard = WATCH.lock().unwrap();
    let Some(w) = guard.as_mut() else { return };
    let now = Instant::now();
    if w.reminder.is_some() || w.grace.is_some_and(|t| now < t) {
        return;
    }
    if !win::sees_windows() {
        return;
    }
    let Some(h) = win::app_window(win::foreground()) else {
        return;
    };
    let title = win::title(h);
    let patterns = jarvis_core::focus::watched(data);
    let Some(p) = matched(&title, &patterns) else {
        // nothing distracting in front any more: the next visit counts again and gets its reminder at once
        w.counted = None;
        w.pardon = None;
        return;
    };
    let spot = Spot {
        window: win::id(h),
        title,
    };
    let allowed = w.snooze.as_ref().is_some_and(|(s, t)| s == p && now < *t)
        || w.pardon
            .as_ref()
            .is_some_and(|(s, t)| *s == spot && now < *t);
    if allowed {
        return;
    }
    if w.counted.as_ref() != Some(&spot) {
        jarvis_core::focus::distracted(data, &spot.title);
        w.counted = Some(spot.clone());
    }
    let browser = win::names(h).iter().any(|n| BROWSERS.contains(&n.as_str()));
    w.reminder = Some((spot, p.clone(), browser));
    drop(guard);
    ui::focus_reminder(app, win::monitor_rect(app, h), state, browser);
}

/// "Back to my task": an app is minimised (nothing is closed); a browser stays, so its other tabs stay at hand.
pub fn back(app: &AppHandle) {
    ui::close_panel(app, "focus-reminder");
    let mut guard = WATCH.lock().unwrap();
    let Some(w) = guard.as_mut() else { return };
    let Some((spot, _, browser)) = w.reminder.take() else {
        return;
    };
    let h = win::from_id(spot.window);
    if browser {
        w.pardon = Some((spot, Instant::now() + PARDON));
        win::activate(h);
    } else {
        win::minimize(h);
        w.grace = Some(Instant::now() + GRACE);
    }
}

/// "I need it for 5 minutes": this site or app is allowed for a while, the focus goes on.
pub fn snooze(app: &AppHandle) {
    ui::close_panel(app, "focus-reminder");
    let mut guard = WATCH.lock().unwrap();
    let Some(w) = guard.as_mut() else { return };
    if let Some((spot, pattern, _)) = w.reminder.take() {
        w.snooze = Some((pattern, Instant::now() + SNOOZE));
        win::activate(win::from_id(spot.window));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_matches_the_list() {
        let list = jarvis_core::focus::patterns("YouTube, X");
        let hit = |t: &str| matched(t, &list).map(String::as_str);
        assert_eq!(hit("Chats - youtube - Firefox"), Some("YouTube"));
        assert_eq!(hit("Accueil / X"), Some(" / X"));
        assert_eq!(hit("budget / xls"), None);
    }
}
