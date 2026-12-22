// A call app opens the microphone (Zoom, Teams, Meet in a browser…): Nemos offers to take notes,
// and offers to stop when the call ends (#642). Nothing is recorded without a click.
use std::time::Duration;

use serde_json::Value;
use tauri::{AppHandle, Manager};

use crate::ui::Host;

const POLL: Duration = Duration::from_secs(3);
/// Polls in a row before a call counts as started: a sound check or a voice note does not.
const START_POLLS: u32 = 2;
/// Polls without the microphone before a call counts as ended: some apps let go of it briefly.
const END_POLLS: u32 = 5;
const WIDTH: f64 = 340.0;
const HEIGHT: f64 = 104.0;

#[derive(Debug, PartialEq)]
enum Prompt {
    Start(String),
    End(String),
    Close,
}

/// What the watcher has seen; `step` is fed one reading per poll.
#[derive(Default)]
struct Watch {
    seen: Option<String>,
    polls: u32,
    offered: Option<String>,
}

impl Watch {
    fn step(&mut self, app: Option<String>, recording: bool) -> Option<Prompt> {
        if app == self.seen {
            self.polls = self.polls.saturating_add(1);
        } else {
            self.seen = app;
            self.polls = 1;
        }
        match (&self.seen, &self.offered) {
            (Some(a), offered) if self.polls >= START_POLLS && offered.as_ref() != Some(a) => {
                self.offered = Some(a.clone());
                // already recording: nothing to offer now, but the end will be
                (!recording).then(|| Prompt::Start(a.clone()))
            }
            (None, Some(o)) if self.polls >= END_POLLS => {
                let o = o.clone();
                self.offered = None;
                Some(if recording {
                    Prompt::End(o)
                } else {
                    Prompt::Close
                })
            }
            _ => None,
        }
    }
}

fn enabled(app: &AppHandle) -> bool {
    let file = app.state::<Host>().data.join("reglages.json");
    let off = std::fs::read_to_string(file)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|s| s.get("callDetect").cloned())
        == Some(Value::Bool(false));
    !off
}

pub fn spawn(app: AppHandle) {
    std::thread::spawn(move || {
        let mut watch = Watch::default();
        loop {
            std::thread::sleep(POLL);
            if !enabled(&app) {
                watch = Watch::default();
                continue;
            }
            let prompt = watch.step(crate::win::call_app(), crate::recorder::active());
            if let Some(prompt) = prompt {
                let handle = app.clone();
                let _ = app.run_on_main_thread(move || show(&handle, prompt));
            }
        }
    });
}

fn show(app: &AppHandle, prompt: Prompt) {
    let open = app.get_webview_window("call");
    let (kind, name) = match prompt {
        Prompt::Start(n) => ("start", n),
        Prompt::End(n) => ("end", n),
        Prompt::Close => {
            if let Some(w) = open {
                let _ = w.destroy();
            }
            return;
        }
    };
    let path = format!("/call.html?kind={kind}&app={}", name.replace(' ', "%20"));
    // the offer is still on screen: a window of the same name cannot be made again at once
    if let Some(w) = open {
        // navigate() keeps the page shown on macOS: the page loads the new offer itself
        let _ = w.eval(format!("location.replace({:?})", path));
        let _ = w.show();
        return;
    }
    // top right, under the menu bar, where the system's own notifications appear
    let (x, y) = app
        .primary_monitor()
        .ok()
        .flatten()
        .map(|m| {
            let scale = m.scale_factor();
            let size = m.size().to_logical::<f64>(scale);
            let at = m.position().to_logical::<f64>(scale);
            (at.x + size.width - WIDTH - 16.0, at.y + 40.0)
        })
        .unwrap_or((40.0, 40.0));
    let _ = crate::ui::builder(app, "call", &path)
        .title("Nemos")
        .inner_size(WIDTH, HEIGHT)
        .position(x, y)
        .resizable(false)
        .decorations(false)
        .always_on_top(true)
        .visible_on_all_workspaces(true)
        .skip_taskbar(true)
        .focused(false)
        .build();
}

/// The page of the small window asks the host (POST /api/bubble).
pub fn command(app: &AppHandle, cmd: &str) {
    if let Some(w) = app.get_webview_window("call") {
        let _ = w.destroy();
    }
    if cmd == "call-notes" {
        crate::ui::show_main(app);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(watch: &mut Watch, readings: &[(Option<&str>, bool)]) -> Vec<Prompt> {
        readings
            .iter()
            .filter_map(|(app, rec)| watch.step(app.map(str::to_owned), *rec))
            .collect()
    }

    #[test]
    fn a_call_is_offered_once_then_its_end() {
        let mut w = Watch::default();
        let zoom = Some("Zoom");
        // one poll alone (a sound check) is not a call
        assert!(run(&mut w, &[(None, false), (zoom, false)]).is_empty());
        assert_eq!(
            run(&mut w, &[(zoom, false)]),
            vec![Prompt::Start("Zoom".into())]
        );
        // still in the call, now recording: asked once only
        assert!(run(&mut w, &[(zoom, true), (zoom, true), (zoom, true)]).is_empty());
        // the microphone let go for a moment: not an end yet
        assert!(run(&mut w, &[(None, true), (None, true), (zoom, true)]).is_empty());
        let end = run(&mut w, &[(None, true); 5]);
        assert_eq!(end, vec![Prompt::End("Zoom".into())]);
    }

    #[test]
    fn a_call_ended_without_recording_only_closes_the_offer() {
        let mut w = Watch::default();
        let teams = Some("Teams");
        run(&mut w, &[(teams, false), (teams, false)]);
        assert_eq!(run(&mut w, &[(None, false); 5]), vec![Prompt::Close]);
    }

    #[test]
    fn a_call_already_recorded_is_not_offered_but_its_end_is() {
        let mut w = Watch::default();
        let meet = Some("Google Chrome");
        assert!(run(&mut w, &[(meet, true), (meet, true)]).is_empty());
        assert_eq!(
            run(&mut w, &[(None, true); 5]),
            vec![Prompt::End("Google Chrome".into())]
        );
    }

    #[test]
    fn another_app_is_a_new_call() {
        let mut w = Watch::default();
        run(&mut w, &[(Some("Zoom"), false), (Some("Zoom"), false)]);
        assert_eq!(
            run(&mut w, &[(Some("Teams"), false), (Some("Teams"), false)]),
            vec![Prompt::Start("Teams".into())]
        );
    }
}
