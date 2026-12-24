// A call app opens the microphone (Zoom, Teams, Meet in a browser…): Nemos offers to take notes,
// and offers to stop when the call ends (#642). It offers too when a meeting of the calendar starts
// (#757). Nothing is recorded without a click.
use std::time::{Duration, Instant};

use serde_json::Value;
use tauri::{AppHandle, Manager};

use crate::ui::Host;

const POLL: Duration = Duration::from_secs(3);
/// Polls in a row before a call counts as started: a sound check or a voice note does not.
const START_POLLS: u32 = 2;
/// Polls without the microphone before a call counts as ended: some apps let go of it briefly.
const END_POLLS: u32 = 5;
/// A browser records voice notes too: it must also have been heard, this many polls (#756).
const HEARD_POLLS: u32 = 3;
const BROWSERS: [&str; 9] = [
    "Google Chrome",
    "Chromium",
    "Arc",
    "Firefox",
    "Microsoft Edge",
    "Brave",
    "Vivaldi",
    "Opera",
    "Dia",
];
/// Polls between two looks at the calendar.
const AGENDA_POLLS: u32 = 10;
/// A call opened this soon after the offer made for a meeting is that meeting: no second offer.
const SAME_MEETING: Duration = Duration::from_secs(15 * 60);
const WIDTH: f64 = 340.0;
const HEIGHT: f64 = 104.0;

#[derive(Debug, PartialEq)]
enum Prompt {
    Start(String),
    /// A meeting of the calendar starts: its id and its title.
    Meeting(String, String),
    End(String),
    Close,
}

/// What the watcher has seen; `step` is fed one reading per poll.
#[derive(Default)]
struct Watch {
    seen: Option<String>,
    polls: u32,
    heard: u32,
    offered: Option<String>,
}

impl Watch {
    /// `heard`: the app is playing sound (asked for a browser only). `quiet`: nothing to offer, the
    /// meeting is already recorded or was already offered; the end of the call still will be.
    fn step(
        &mut self,
        app: Option<String>,
        heard: bool,
        recording: bool,
        quiet: bool,
    ) -> Option<Prompt> {
        if app == self.seen {
            self.polls = self.polls.saturating_add(1);
        } else {
            self.seen = app;
            self.polls = 1;
            self.heard = 0;
        }
        self.heard += u32::from(heard);
        let is_call = |a: &String| !is_browser(a) || self.heard >= HEARD_POLLS;
        match (&self.seen, &self.offered) {
            (Some(a), offered)
                if self.polls >= START_POLLS && offered.as_ref() != Some(a) && is_call(a) =>
            {
                self.offered = Some(a.clone());
                // already recording: nothing to offer now, but the end will be
                (!recording && !quiet).then(|| Prompt::Start(a.clone()))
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

fn is_browser(app: &str) -> bool {
    BROWSERS.contains(&app)
}

/// The meetings of the calendar: each is offered once, by the calendar or by its call.
#[derive(Default)]
struct Meetings {
    seen: Vec<String>,
    offered: Option<Instant>,
}

impl Meetings {
    fn step(&mut self, meeting: Option<(String, String)>, busy: bool) -> Option<Prompt> {
        let (id, title) = meeting?;
        if self.seen.contains(&id) {
            return None;
        }
        self.seen.push(id.clone());
        if busy {
            return None;
        }
        self.offered = Some(Instant::now());
        Some(Prompt::Meeting(id, title))
    }

    fn just_offered(&self) -> bool {
        self.offered.is_some_and(|t| t.elapsed() < SAME_MEETING)
    }
}

/// The meeting starting now, from the server that reads the calendars.
fn meeting_now(app: &AppHandle) -> Option<(String, String)> {
    let url = format!("http://127.0.0.1:{}/api/agenda/now", crate::ui::port(app));
    let answer: Value = tauri::async_runtime::block_on(async {
        reqwest::Client::new()
            .get(url)
            .timeout(Duration::from_secs(20))
            .send()
            .await?
            .json()
            .await
    })
    .ok()?;
    let text = |key: &str| Some(answer["meeting"][key].as_str()?.to_owned());
    Some((text("id")?, text("title")?))
}

/// A setting of the page, on unless switched off.
fn enabled(app: &AppHandle, key: &str) -> bool {
    let file = app.state::<Host>().data.join("reglages.json");
    let off = std::fs::read_to_string(file)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|s| s.get(key).cloned())
        == Some(Value::Bool(false));
    !off
}

pub fn spawn(app: AppHandle) {
    std::thread::spawn(move || {
        let mut watch = Watch::default();
        let mut meetings = Meetings::default();
        let mut polls = 0u32;
        loop {
            std::thread::sleep(POLL);
            let recording = crate::recorder::active();
            let mut prompt = None;
            if enabled(&app, "callDetect") {
                let call = crate::win::call_app();
                let heard = call
                    .as_deref()
                    .is_some_and(|a| is_browser(a) && crate::win::plays(a));
                prompt = watch.step(call, heard, recording, meetings.just_offered());
            } else {
                watch = Watch::default();
            }
            polls = (polls + 1) % AGENDA_POLLS;
            if polls == 0 && prompt.is_none() && enabled(&app, "meetingOffer") {
                prompt = meetings.step(meeting_now(&app), recording || watch.offered.is_some());
            }
            if let Some(prompt) = prompt {
                let handle = app.clone();
                let _ = app.run_on_main_thread(move || show(&handle, prompt));
            }
        }
    });
}

fn show(app: &AppHandle, prompt: Prompt) {
    let open = app.get_webview_window("call");
    let (kind, name, event) = match prompt {
        Prompt::Start(n) => ("start", n, String::new()),
        Prompt::Meeting(id, title) => ("meeting", title, id),
        Prompt::End(n) => ("end", n, String::new()),
        Prompt::Close => {
            if let Some(w) = open {
                let _ = w.destroy();
            }
            return;
        }
    };
    // a title may hold anything: encoded here, read back by URLSearchParams
    let query = [
        ("kind", kind),
        ("app", name.as_str()),
        ("event", event.as_str()),
    ];
    let Ok(url) = reqwest::Url::parse_with_params("http://localhost/call.html", query) else {
        return;
    };
    let path = format!("/call.html?{}", url.query().unwrap_or_default());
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
            .filter_map(|(app, rec)| watch.step(app.map(str::to_owned), true, *rec, false))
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
        assert!(run(&mut w, &[(meet, true), (meet, true), (meet, true)]).is_empty());
        assert_eq!(
            run(&mut w, &[(None, true); 5]),
            vec![Prompt::End("Google Chrome".into())]
        );
    }

    #[test]
    fn a_browser_must_be_heard_too() {
        let chrome = || Some("Google Chrome".to_owned());
        let mut w = Watch::default();
        // a voice note, however long, with the beep of the page
        assert_eq!(w.step(chrome(), true, false, false), None);
        for _ in 0..20 {
            assert_eq!(w.step(chrome(), false, false, false), None);
        }
        assert_eq!(w.step(None, true, false, false), None);
        // a call: the other side speaks now and then
        let mut offers = Vec::new();
        for i in 0..12 {
            offers.extend(w.step(chrome(), i % 3 == 0, false, false));
        }
        assert_eq!(offers, vec![Prompt::Start("Google Chrome".into())]);
        // nobody speaks: the call goes on as long as the microphone is open
        for _ in 0..20 {
            assert_eq!(w.step(chrome(), false, true, false), None);
        }
    }

    #[test]
    fn a_meeting_is_offered_once_by_the_calendar_or_by_its_call() {
        let standup = || Some(("a|1".to_owned(), "Point".to_owned()));
        let mut m = Meetings::default();
        assert_eq!(m.step(None, false), None);
        assert!(!m.just_offered());
        assert_eq!(
            m.step(standup(), false),
            Some(Prompt::Meeting("a|1".into(), "Point".into()))
        );
        assert_eq!(m.step(standup(), false), None);
        // its call opens: no second offer, but its end is
        let mut w = Watch::default();
        let zoom = || Some("Zoom".to_owned());
        for _ in 0..3 {
            assert_eq!(w.step(zoom(), false, false, m.just_offered()), None);
        }
        let end: Vec<Prompt> = (0..5)
            .filter_map(|_| w.step(None, false, true, m.just_offered()))
            .collect();
        assert_eq!(end, vec![Prompt::End("Zoom".into())]);
        // the call came first: the calendar says nothing, not even once it is over
        let mut m = Meetings::default();
        assert_eq!(m.step(standup(), true), None);
        assert_eq!(m.step(standup(), false), None);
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
