// The recorder side of a meeting (#159, #477): the state the page shows, the commands sent to the
// recorder (Nemos.exe, or the Tauri host later), and the chunks it posts back. Port of the recorder
// part of meetings.js. The chunks are stored, and transcribe.rs turns them into text.

use std::path::Path;
use std::sync::{Mutex, OnceLock};

use serde_json::{json, Value};

use crate::js::string;
use crate::meetings;

/// Listening left on for nothing: a chunk whose loudest frame stays under this on both tracks is silence.
const IDLE_PEAK: f64 = 0.003;
const IDLE_WARN: f64 = 300.0;
const IDLE_STOP: f64 = 900.0;

struct Current {
    id: String,
    rec: i64,
    title: String,
    started_at: String,
    recording: bool,
    stopping: bool,
    mic: f64,
    sys: f64,
    elapsed: f64,
    error: String,
    mic_error: String,
    sys_error: String,
    live: bool,
    stream: bool,
    live_fallback: String,
    idle_seconds: f64,
    idle_stopped: bool,
    last_beat: i64,
}

struct State {
    current: Option<Current>,
    live_mode: bool,
    stream_ready: bool,
}

fn state() -> &'static Mutex<State> {
    static S: OnceLock<Mutex<State>> = OnceLock::new();
    S.get_or_init(|| {
        Mutex::new(State {
            current: None,
            live_mode: false,
            stream_ready: false,
        })
    })
}

fn lock() -> std::sync::MutexGuard<'static, State> {
    state().lock().unwrap_or_else(|e| e.into_inner())
}

fn clients_tx() -> &'static tokio::sync::broadcast::Sender<String> {
    static TX: OnceLock<tokio::sync::broadcast::Sender<String>> = OnceLock::new();
    TX.get_or_init(|| tokio::sync::broadcast::channel(64).0)
}

/// A recorder (Nemos.exe) listening for commands. The SSE handler holds one.
pub fn subscribe() -> tokio::sync::broadcast::Receiver<String> {
    clients_tx().subscribe()
}

pub fn recorder_ready() -> bool {
    clients_tx().receiver_count() > 0
}

/// Sends a command to every recorder listening (meetings.js `sendRecorder`).
pub fn send_recorder(cmd: &Value) -> usize {
    let tx = clients_tx();
    let _ = tx.send(format!("data: {cmd}\n\n"));
    tx.receiver_count()
}

/// Sets what the settings say: "En direct" and whether a true stream can run now.
pub fn configure(live_mode: bool, stream_ready: bool) {
    let mut st = lock();
    st.live_mode = live_mode;
    st.stream_ready = stream_ready;
}

/// What the page shows (meetings.js `publicState`).
pub fn public_state() -> Value {
    let st = lock();
    let mode = json!({
        "liveMode": st.live_mode,
        "streamReady": st.stream_ready,
        "recorderReady": recorder_ready(),
    });
    let Some(c) = &st.current else {
        let mut o = json!({ "active": false });
        merge(&mut o, &mode);
        return o;
    };
    let idle_warn = c.recording && !c.stopping && c.idle_seconds >= IDLE_WARN;
    json!({
        "active": true,
        "id": c.id,
        "title": c.title,
        "startedAt": c.started_at,
        "recording": c.recording,
        "stopping": c.stopping,
        "mic": c.mic,
        "sys": c.sys,
        "elapsed": c.elapsed,
        "error": c.error,
        "micError": c.mic_error,
        "sysError": c.sys_error,
        "live": c.live,
        "stream": c.stream,
        "liveFallback": c.live_fallback,
        "idleSeconds": c.idle_seconds.round(),
        "idleWarn": idle_warn,
        "idleStopAt": IDLE_STOP,
        "idleStopped": c.idle_stopped,
        "liveMode": st.live_mode,
        "streamReady": st.stream_ready,
        "recorderReady": recorder_ready(),
    })
}

fn merge(target: &mut Value, extra: &Value) {
    if let (Some(t), Some(e)) = (target.as_object_mut(), extra.as_object()) {
        for (k, v) in e {
            t.insert(k.clone(), v.clone());
        }
    }
}

/// Tells the page the state changed (meetings.js `push`).
pub fn notify_page() {
    crate::turns::broadcast_value(&json!({ "action": "meeting", "state": public_state() }));
}

/// A meeting is being recorded (meetings.js `start`). Without a recorder listening, it is refused.
pub fn start(data_dir: &Path, body: &Value) -> Value {
    if recorder_ready() {
        // a recorder is listening: the real start is the recorder's job, driven below
    } else {
        return json!({ "error": "L'enregistrement passe par l'application Nemos (icône près de l'horloge). Lance Nemos depuis le Bureau, puis réessaie." });
    }
    // before the recorder's lock, as everywhere
    let editing = meetings::editing();
    let mut st = lock();
    if let Some(c) = &st.current {
        if c.recording || c.stopping {
            return json!({ "error": "Une réunion est déjà en cours d'enregistrement." });
        }
    }
    let id = string(body.get("id"));
    let m = if id.is_empty() {
        None
    } else {
        meetings::read(data_dir, &id)
    };
    if !id.is_empty() && m.is_none() {
        return json!({ "error": "Note introuvable." });
    }
    let mut m = m.unwrap_or_else(|| meetings::create(data_dir, body));
    let rec = m
        .get("recordings")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|r| r.get("rec").and_then(Value::as_i64).unwrap_or(0))
                .max()
                .unwrap_or(0)
        })
        .unwrap_or(0)
        + 1;
    let now = meetings::now_iso();
    if let Some(a) = m.get_mut("recordings").and_then(Value::as_array_mut) {
        a.push(json!({ "rec": rec, "startedAt": now, "endedAt": null }));
    }
    let mid = string(m.get("id"));
    if string(m.get("startedAt")).is_empty() {
        m["startedAt"] = json!(now);
    }
    m["status"] = json!("enregistrement");
    m["transcriptFinal"] = json!(false);
    // nowhere to keep the note (read-only folder, full disk): the meeting would be recorded for nothing
    if meetings::write_note(data_dir, &m).is_err() {
        return json!({ "error": meetings::CANNOT_WRITE });
    }
    let title = string(m.get("title"));
    let audio_dir = meetings::folder(data_dir)
        .0
        .join(&mid)
        .join("audio")
        .join(format!("r{rec}"));
    let _ = std::fs::create_dir_all(&audio_dir);
    let live = st.live_mode;
    let stream = live && st.stream_ready;
    st.current = Some(Current {
        id: mid.clone(),
        rec,
        title,
        started_at: now,
        recording: true,
        stopping: false,
        mic: 0.0,
        sys: 0.0,
        elapsed: 0.0,
        error: String::new(),
        mic_error: String::new(),
        sys_error: String::new(),
        live,
        stream,
        live_fallback: String::new(),
        idle_seconds: 0.0,
        idle_stopped: false,
        last_beat: crate::code_sessions::now_ms(),
    });
    drop(st);
    // after the recorder's lock: a slow Markdown copy must not hold the page's state
    drop(editing);
    if stream {
        crate::stt_live::start(&mid, rec);
    }
    send_recorder(&json!({
        "cmd": "start", "id": mid, "dir": audio_dir.to_string_lossy(), "live": live && !stream, "stream": stream
    }));
    notify_page();
    json!({ "ok": true, "meeting": public_state(), "id": mid })
}

pub fn stop() -> Value {
    let mut st = lock();
    let Some(c) = st.current.as_mut() else {
        return json!({ "error": "Aucun enregistrement en cours." });
    };
    if !c.recording {
        return json!({ "error": "Aucun enregistrement en cours." });
    }
    c.stopping = true;
    let id = c.id.clone();
    drop(st);
    send_recorder(&json!({ "cmd": "stop", "id": id }));
    notify_page();
    json!({ "ok": true })
}

/// The note being recorded was deleted (#771): nobody could stop the recording any more. The state is
/// freed at once, and the recorder closes the microphone without writing what it still holds.
pub fn discard(id: &str) {
    {
        let mut st = lock();
        if !st.current.as_ref().is_some_and(|c| c.id == id) {
            return;
        }
        st.current = None;
    }
    crate::stt_live::stop();
    send_recorder(&json!({ "cmd": "discard", "id": id }));
    notify_page();
}

/// "En direct" on or off (meetings.js `setLive`): a stream when one can run, short chunks otherwise.
pub fn set_live(on: bool, reason: &str) -> bool {
    let mut st = lock();
    let stream = on && st.stream_ready;
    let Some(c) = st.current.as_mut() else {
        return false;
    };
    if !c.recording || c.stopping || c.live == on {
        return false;
    }
    let (id, rec) = (c.id.clone(), c.rec);
    c.live = on;
    c.stream = stream;
    c.live_fallback = if on { String::new() } else { reason.to_owned() };
    drop(st);
    if stream {
        crate::stt_live::start(&id, rec);
    } else {
        crate::stt_live::stop();
    }
    send_recorder(&json!({ "cmd": "chunking", "id": id, "live": on && !stream }));
    send_recorder(&json!({ "cmd": "stream", "id": id, "on": stream }));
    notify_page();
    true
}

/// Short chunks only: the backlog and failure checks of transcribe.rs apply to them, never to a stream.
pub fn is_live(id: &str) -> bool {
    matches!(&lock().current, Some(c) if c.id == id && c.recording && c.live && !c.stream)
}

/// The recorder's own status (meetings.js `status`).
pub fn status(data_dir: &Path, s: &Value) {
    let mut st = lock();
    let Some(c) = st.current.as_mut() else {
        return;
    };
    if string(s.get("id")) != c.id {
        return;
    }
    c.last_beat = crate::code_sessions::now_ms();
    c.mic = crate::js::number(s.get("mic")).clamp(0.0, 1.0);
    c.sys = crate::js::number(s.get("sys")).clamp(0.0, 1.0);
    c.elapsed = crate::js::number(s.get("elapsed"));
    c.mic_error = string(s.get("micError"));
    c.sys_error = string(s.get("sysError"));
    let write_error = string(s.get("writeError"));
    let lost = crate::js::number(s.get("lostSeconds")).round() as i64;
    if !write_error.is_empty() {
        c.error = format!(
            "L'audio n'a pas pu être enregistré sur le disque ({write_error}). Ce passage de la réunion est perdu."
        );
    } else if lost > 0 {
        c.error = format!("{lost} s d'audio n'ont pas pu être enregistrées sur le disque.");
    }
    let recording = s.get("recording") != Some(&Value::Bool(false));
    if !recording && c.recording {
        drop(st);
        finish(data_dir);
        return;
    }
    drop(st);
    notify_page();
}

/// The recording ended (meetings.js `finish`).
fn finish(data_dir: &Path) {
    let (id, rec, idle_stopped) = {
        let st = lock();
        match &st.current {
            Some(c) => (c.id.clone(), c.rec, c.idle_stopped),
            None => return,
        }
    };
    let editing = meetings::editing();
    if let Some(mut m) = meetings::read(data_dir, &id) {
        let now = meetings::now_iso();
        if let Some(a) = m.get_mut("recordings").and_then(Value::as_array_mut) {
            if let Some(r) = a.iter_mut().find(|r| {
                r.get("rec").and_then(Value::as_i64).unwrap_or(0) == rec
                    && string(r.get("endedAt")).is_empty()
            }) {
                r["endedAt"] = json!(now);
                if idle_stopped {
                    r["stoppedBy"] = json!("silence");
                }
            }
        }
        m["endedAt"] = json!(now);
        m["status"] = json!("enregistrée");
        meetings::write(data_dir, &m);
    }
    drop(editing);
    {
        let mut st = lock();
        if let Some(c) = st.current.as_mut() {
            c.recording = false;
            c.stopping = false;
            c.stream = false;
        }
    }
    crate::stt_live::stop();
    notify_page();
    {
        // it edits the note too, and the last chunk may still be on its way
        let _editing = meetings::editing();
        crate::transcribe::on_recording_ended(&id);
    }
    // the state stays a few seconds, so the page can show "terminé"
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(8000));
        let mut st = lock();
        if st.current.as_ref().map(|c| c.id.clone()) == Some(id.clone())
            && !st.current.as_ref().is_some_and(|c| c.recording)
        {
            st.current = None;
        }
        drop(st);
        notify_page();
    });
}

/// A chunk the recorder wrote to disk (meetings.js `chunk`). Stored as-is; transcription keeps it waiting.
pub fn chunk(data_dir: &Path, c: &Value) -> Value {
    let id = string(c.get("id"));
    let Some(entry) = add_chunk(data_dir, &id, c) else {
        return json!({ "error": "Réunion inconnue." });
    };
    idle(&id, &entry);
    crate::transcribe::enqueue(&id, &entry);
    json!({ "ok": true })
}

/// Writes a chunk into its note, and returns the note's entry for it.
fn add_chunk(data_dir: &Path, id: &str, c: &Value) -> Option<Value> {
    // the last chunk and the end of the recording arrive together: one of them at a time in the note
    let _editing = meetings::editing();
    let mut m = meetings::read(data_dir, id)?;
    let audio_root = meetings::folder(data_dir).0.join(id).join("audio");
    let inside = |f: &str| -> bool {
        if f.is_empty() {
            return false;
        }
        let p = crate::app_code::absolutize(f);
        p.starts_with(&audio_root) && p.exists()
    };
    let rel = |f: &str| -> Value {
        if !inside(f) {
            return Value::Null;
        }
        let p = crate::app_code::absolutize(f);
        let r = p
            .strip_prefix(&audio_root)
            .map(|x| x.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        json!(r)
    };
    let rec_dir = string(c.get("mic"));
    let rec_dir = Path::new(&rec_dir)
        .parent()
        .map(|p| {
            p.file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default()
        })
        .unwrap_or_default();
    let rec = {
        let r = crate::regex_once::optional_regex(r"^r\d+$").unwrap();
        if r.is_match(&rec_dir) {
            rec_dir[1..].parse::<i64>().unwrap_or(1)
        } else {
            let st = lock();
            match &st.current {
                Some(cur) if cur.id == id => cur.rec,
                _ => 1,
            }
        }
    };
    let entry = json!({
        "rec": rec,
        "index": c.get("index").and_then(Value::as_i64).unwrap_or(0),
        "offset": crate::js::number(c.get("offset")),
        "duration": crate::js::number(c.get("duration")),
        "overlap": crate::js::number(c.get("overlap")),
        "micPeak": crate::js::number(c.get("micPeak")),
        "sysPeak": crate::js::number(c.get("sysPeak")),
        "mic": rel(&string(c.get("mic"))),
        "sys": rel(&string(c.get("sys"))),
        "audio": true,
        "transcribed": false,
    });
    let index = entry.get("index").and_then(Value::as_i64).unwrap_or(0);
    let mut chunks: Vec<Value> = m
        .get("chunks")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|x| {
            !(x.get("rec").and_then(Value::as_i64).unwrap_or(1) == rec
                && x.get("index").and_then(Value::as_i64).unwrap_or(0) == index)
        })
        .collect();
    chunks.push(entry.clone());
    chunks.sort_by_key(|x| {
        (
            x.get("rec").and_then(Value::as_i64).unwrap_or(1),
            x.get("index").and_then(Value::as_i64).unwrap_or(0),
        )
    });
    m["chunks"] = json!(chunks);
    meetings::write(data_dir, &m);
    Some(entry)
}

/// Counts the silence of a chunk of the recording in progress (meetings.js `idle`). Returns "stop" when it stopped it.
fn idle(id: &str, entry: &Value) -> Option<&'static str> {
    let peak = crate::js::number(entry.get("micPeak")).max(crate::js::number(entry.get("sysPeak")));
    let quiet = peak < IDLE_PEAK;
    let duration = crate::js::number(entry.get("duration"));
    let overlap = crate::js::number(entry.get("overlap"));
    let mut should_stop = false;
    let mut crossed = false;
    {
        let mut st = lock();
        let c = st.current.as_mut()?;
        // one lock for the check and the count: a caller that held it while calling here hung the server
        if c.id != id || !c.recording || c.stopping {
            return None;
        }
        let before = c.idle_seconds;
        c.idle_seconds = if quiet {
            before + (duration - overlap).max(0.0)
        } else {
            0.0
        };
        if c.idle_seconds >= IDLE_STOP {
            c.idle_stopped = true;
            should_stop = true;
        }
        if (before >= IDLE_WARN) != (c.idle_seconds >= IDLE_WARN) {
            crossed = true;
        }
    }
    if should_stop {
        stop();
        return Some("stop");
    }
    if crossed {
        notify_page();
    }
    None
}

/// Raw audio for the live stream (meetings.js `pcm`): 16 kHz mono 16-bit, both tracks; `at` = first sample since the start.
pub fn pcm(id: &str, at: i64, mic: &[u8], sys: &[u8]) {
    let rec = match &lock().current {
        Some(c) if c.id == id && c.recording && c.stream => c.rec,
        _ => return,
    };
    crate::stt_live::pcm(id, rec, at, mic, sys);
}

/// The stream gave up (meetings.js `streamFailed`).
pub fn stream_failed(id: &str, reason: &str) -> bool {
    let mut st = lock();
    let Some(c) = st.current.as_mut() else {
        return false;
    };
    if c.id != id || !c.stream {
        return false;
    }
    c.stream = false;
    c.live = false;
    c.live_fallback = reason.to_owned();
    drop(st);
    send_recorder(&json!({ "cmd": "stream", "id": id, "on": false }));
    notify_page();
    true
}

/// "Continuer" under "Toujours là ?" (#477): forget the silence counted so far.
pub fn keep_listening() -> Value {
    let mut st = lock();
    let Some(c) = st.current.as_mut() else {
        return json!({ "error": "Aucun enregistrement en cours." });
    };
    c.idle_seconds = 0.0;
    c.idle_stopped = false;
    drop(st);
    notify_page();
    json!({ "ok": true })
}

/// macOS asks for two permissions the first time: says why beforehand, once.
pub fn first_use_notice(data_dir: &Path) -> &'static str {
    let shown = data_dir.join("enregistrement-mac.json");
    if !cfg!(target_os = "macos") || shown.exists() {
        return "";
    }
    let _ = std::fs::write(shown, "{}");
    "macOS va te demander deux autorisations pour Nemos : le micro, et l'enregistrement de l'audio de l'ordinateur. Accepte les deux : elles servent seulement à entendre la réunion, Nemos ne filme rien."
}

/// Why recording is unavailable on this system (recorder.js `unavailableMessage`); "" on Windows,
/// where the launcher records.
pub fn unavailable_message() -> String {
    if cfg!(target_os = "linux") {
        "Pour enregistrer les réunions, Nemos a besoin du paquet « pulseaudio-utils ». Installe-le (sudo apt install pulseaudio-utils), puis réessaie.".to_owned()
    } else if cfg!(target_os = "macos") {
        "Pour enregistrer les réunions sur Mac, installe Nemos avec le fichier Nemos-Desktop-macOS.dmg."
            .to_owned()
    } else {
        String::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The state is shared by the whole process: one of these tests at a time.
    fn alone() -> std::sync::MutexGuard<'static, ()> {
        static ONE: Mutex<()> = Mutex::new(());
        ONE.lock().unwrap_or_else(|e| e.into_inner())
    }

    #[cfg(unix)]
    #[test]
    fn refuses_to_start_when_the_note_cannot_be_written() {
        use std::os::unix::fs::PermissionsExt;
        let _one = alone();
        let mut recorder = subscribe();
        let dir = tempfile::tempdir().unwrap();
        let notes = meetings::folder(dir.path()).0;
        std::fs::create_dir_all(&notes).unwrap();
        std::fs::set_permissions(&notes, std::fs::Permissions::from_mode(0o555)).unwrap();
        let r = start(dir.path(), &json!({}));
        std::fs::set_permissions(&notes, std::fs::Permissions::from_mode(0o755)).unwrap();
        // a meeting recorded with nowhere to keep it would be lost: nothing starts
        assert_eq!(r["error"], meetings::CANNOT_WRITE);
        assert!(!public_state()["active"].as_bool().unwrap());
        assert!(
            recorder.try_recv().is_err(),
            "le micro a reçu l'ordre de démarrer"
        );
    }

    /// Enough ends of a recording for two threads to meet in the same note.
    const TURNS: usize = 40;

    #[test]
    fn refuses_to_start_without_a_recorder() {
        let _one = alone();
        let dir = tempfile::tempdir().unwrap();
        let r = start(dir.path(), &json!({}));
        assert!(r.get("error").is_some());
        assert!(!public_state()["active"].as_bool().unwrap());
    }

    #[test]
    fn refuses_to_stop_without_a_recording() {
        let _one = alone();
        assert!(stop().get("error").is_some());
    }

    #[test]
    fn the_last_chunk_and_the_end_of_a_recording_both_reach_the_note() {
        let _one = alone();
        let dir = tempfile::tempdir().unwrap();
        let _commands = subscribe();
        // the app posts the last chunk and "recording: false" without waiting for the first answer:
        // two threads of the server edit the same note
        for _ in 0..TURNS {
            let id = string(start(dir.path(), &json!({})).get("id"));
            stop();
            let gate = std::sync::Arc::new(std::sync::Barrier::new(2));
            let (path, note, go) = (dir.path().to_owned(), id.clone(), gate.clone());
            let last_chunk = std::thread::spawn(move || {
                go.wait();
                add_chunk(
                    &path,
                    &note,
                    &json!({ "index": 1, "duration": 1.0, "micPeak": 0.2 }),
                );
            });
            let (path, note, go) = (dir.path().to_owned(), id.clone(), gate);
            let end = std::thread::spawn(move || {
                go.wait();
                status(&path, &json!({ "id": note, "recording": false }));
            });
            last_chunk.join().unwrap();
            end.join().unwrap();

            let m = meetings::read(dir.path(), &id).expect("the note can still be read");
            assert_eq!(m["status"], "enregistrée");
            assert!(!string(m.get("endedAt")).is_empty());
            assert_eq!(m["chunks"].as_array().map(Vec::len), Some(1));
            // the state stays eight seconds after an end: the next test must not find it
            discard(&id);
        }
    }

    #[test]
    fn a_chunk_transcribed_while_the_recording_ends_keeps_the_end() {
        let _one = alone();
        let dir = tempfile::tempdir().unwrap();
        let _commands = subscribe();
        // a silent chunk needs no service: its turn in the queue only rewrites the note, from the
        // thread of the queue, while a thread of the server writes the end of the recording
        for _ in 0..TURNS {
            let id = string(start(dir.path(), &json!({})).get("id"));
            let silent = json!({ "index": 1, "duration": 1.0, "micPeak": 0.0, "sysPeak": 0.0 });
            let entry = add_chunk(dir.path(), &id, &silent).unwrap();
            stop();
            let gate = std::sync::Arc::new(std::sync::Barrier::new(2));
            let (path, note, go) = (dir.path().to_owned(), id.clone(), gate.clone());
            let queue = std::thread::spawn(move || {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .build()
                    .unwrap();
                go.wait();
                runtime.block_on(crate::transcribe::handle_chunk(&path, &note, &entry));
            });
            let (path, note, go) = (dir.path().to_owned(), id.clone(), gate);
            let end = std::thread::spawn(move || {
                go.wait();
                status(&path, &json!({ "id": note, "recording": false }));
            });
            queue.join().unwrap();
            end.join().unwrap();

            let m = meetings::read(dir.path(), &id).expect("the note can still be read");
            assert_eq!(m["status"], "enregistrée");
            assert!(!string(m.get("endedAt")).is_empty());
            assert_eq!(m["chunks"][0]["transcribed"], true);
            discard(&id);
        }
    }

    #[test]
    fn a_recording_that_starts_waits_for_the_other_edits() {
        let _one = alone();
        let dir = tempfile::tempdir().unwrap();
        let _commands = subscribe();
        let id = string(meetings::create(dir.path(), &json!({})).get("id"));
        let m = meetings::tests::waits_its_turn(dir.path(), &id, || {
            start(dir.path(), &json!({ "id": id }));
        });
        assert_eq!(m.unwrap()["status"], "enregistrement");
        discard(&id);
    }

    #[test]
    fn deleting_the_recorded_note_frees_the_recorder() {
        let _one = alone();
        let dir = tempfile::tempdir().unwrap();
        let mut commands = subscribe();
        let first = string(start(dir.path(), &json!({})).get("id"));
        let other = string(meetings::create(dir.path(), &json!({})).get("id"));

        meetings::remove(dir.path(), &other);
        assert_eq!(public_state()["recording"], true);

        meetings::remove(dir.path(), &first);
        assert_eq!(public_state()["active"], false);
        let sent: Vec<String> = std::iter::from_fn(|| commands.try_recv().ok()).collect();
        assert!(sent.last().unwrap().contains(r#""cmd":"discard""#));

        // a late status of the deleted recording changes nothing, and another meeting can start
        status(dir.path(), &json!({ "id": first, "recording": true }));
        assert_eq!(public_state()["active"], false);
        let second = start(dir.path(), &json!({}));
        assert_eq!(second["ok"], true);
        discard(&string(second.get("id")));
    }

    #[test]
    fn a_chunk_of_the_running_recording_counts_its_silence() {
        let _one = alone();
        let dir = tempfile::tempdir().unwrap();
        let _commands = subscribe();
        let id = string(start(dir.path(), &json!({})).get("id"));
        let quiet = json!({ "duration": 60.0, "overlap": 1.0, "micPeak": 0.0, "sysPeak": 0.0 });

        // on its own thread: a lock taken twice hangs for good, and must fail the test instead
        let (done, wait) = std::sync::mpsc::channel();
        let path = dir.path().to_owned();
        let mut posted = quiet.clone();
        posted["id"] = json!(id);
        posted["index"] = json!(1);
        std::thread::spawn(move || {
            // the way the app posts it; the transcription it queues needs a runtime
            let runtime = tokio::runtime::Builder::new_current_thread()
                .build()
                .unwrap();
            runtime.block_on(async { chunk(&path, &posted) });
            let _ = done.send(());
        });
        assert!(
            wait.recv_timeout(std::time::Duration::from_secs(5)).is_ok(),
            "the first chunk of a recording never returns: the recorder's lock is taken twice"
        );
        assert_eq!(public_state()["idleSeconds"], 59.0);

        // a late chunk of another note is not this recording's silence
        idle("another-note", &quiet);
        assert_eq!(public_state()["idleSeconds"], 59.0);
        discard(&id);
    }
}
