// The transcription of a meeting's chunks (#363): a queue, one chunk at a time, the assembly of the
// segments into the meeting's transcript, the overlap between chunks, and the AI clean-up at the end.
// Port of transcribe.js. The live stream is in stt_live.rs.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use serde_json::{json, Value};

use crate::js::string;
use crate::meetings;

/// Peak under which a track is not sent for transcription.
const SILENCE: f64 = 0.0005;
const QUIET_PEAK: f64 = 0.05;
const SHORT_CHUNK: f64 = 8.0;
const IDLE_PEAK: f64 = 0.003;
const OVERLAP_MATCH: f64 = 0.6;
const FIX_BATCH_CHARS: usize = 6000;
const FIX_CONTEXT: usize = 2;
const MAX_TRIES: u32 = 6;
const LIVE_BACKLOG: usize = 4;

#[derive(Clone, PartialEq)]
struct Job {
    id: String,
    rec: i64,
    index: i64,
}

fn job_key(j: &Job) -> String {
    format!("{}|{}|{}", j.id, j.rec, j.index)
}

struct Tx {
    data_dir: PathBuf,
    queue: Vec<Job>,
    running: bool,
    pause_until: i64,
    tries: HashMap<String, u32>,
    health: HashMap<String, (String, String)>,
}

fn state() -> &'static Mutex<Tx> {
    static S: OnceLock<Mutex<Tx>> = OnceLock::new();
    S.get_or_init(|| {
        Mutex::new(Tx {
            data_dir: PathBuf::new(),
            queue: Vec::new(),
            running: false,
            pause_until: 0,
            tries: HashMap::new(),
            health: HashMap::new(),
        })
    })
}

fn lock() -> std::sync::MutexGuard<'static, Tx> {
    state().lock().unwrap_or_else(|e| e.into_inner())
}

/// Where the meetings and the log live. Called once at startup.
pub fn init(data_dir: &Path) {
    let mut st = lock();
    st.data_dir = data_dir.to_path_buf();
    drop(st);
    // a chunk left waiting by a previous run is picked up again
    if tokio::runtime::Handle::try_current().is_err() {
        return;
    }
    let dir = data_dir.to_path_buf();
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(5000)).await;
        resume_pending(&dir);
    });
}

fn log(data_dir: &Path, event: &str, j: Option<&Job>, fields: &[(&str, String)]) {
    let file = data_dir.join("transcription.log");
    if let Ok(m) = std::fs::metadata(&file) {
        if m.len() > 512 * 1024 {
            let old = file.with_file_name("transcription.old.log");
            let _ = std::fs::rename(&file, old);
        }
    }
    let who = match j {
        Some(j) => {
            let mut s = j.id.clone();
            if j.rec != 0 {
                s += &format!(" r{}", j.rec);
            }
            s += &format!(" #{}", j.index);
            s
        }
        None => String::new(),
    };
    let mut parts = vec![
        chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
        event.to_owned(),
        who,
    ];
    for (k, v) in fields {
        if !v.is_empty() {
            parts.push(format!("{k}={v}"));
        }
    }
    let _ = std::fs::create_dir_all(data_dir);
    use std::io::Write;
    if let Ok(mut h) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&file)
    {
        let _ = h.write_all((parts.join(" ") + "\n").as_bytes());
    }
}

fn now() -> i64 {
    crate::code_sessions::now_ms()
}

/// Where the meetings live, for the live stream.
pub(crate) fn data_dir() -> PathBuf {
    lock().data_dir.clone()
}

/// A line of the log about the live stream of a recording.
pub(crate) fn log_live(
    data_dir: &Path,
    event: &str,
    id: &str,
    rec: i64,
    fields: &[(&str, String)],
) {
    let j = Job {
        id: id.to_owned(),
        rec,
        index: 0,
    };
    log(data_dir, event, Some(&j), fields);
}

/// Tells the page that a meeting's transcript changed (server.js `sendTranscript`).
pub(crate) fn notify(id: &str, payload: Value) {
    let mut base = json!({ "action": "transcript", "id": id });
    if let (Some(o), Some(p)) = (base.as_object_mut(), payload.as_object()) {
        for (k, v) in p {
            o.insert(k.clone(), v.clone());
        }
    }
    crate::turns::broadcast_value(&base);
}

fn notify_health() {
    crate::turns::broadcast_value(&json!({ "action": "transcription", "health": health_list() }));
}

/// Chunks that still have their audio but no text, per meeting (transcribe.js `healthList`).
pub fn health_list() -> Value {
    let data_dir = lock().data_dir.clone();
    let mut out: Vec<Value> = Vec::new();
    let ids: Vec<String> = lock().health.keys().cloned().collect();
    for id in ids {
        let Some(m) = meetings::read(&data_dir, &id) else {
            lock().health.remove(&id);
            continue;
        };
        let pending = pending_count(&data_dir, &id);
        if pending == 0 {
            lock().health.remove(&id);
            continue;
        }
        let (code, error) = lock().health.get(&id).cloned().unwrap_or_default();
        out.push(json!({
            "id": id,
            "title": string(m.get("title")),
            "code": code,
            "error": error,
            "pending": pending
        }));
    }
    json!(out)
}

/// The chunks still waiting, per meeting (transcribe.js `pendingCount`).
pub fn pending_count(data_dir: &Path, id: &str) -> u64 {
    let Some(m) = meetings::read(data_dir, id) else {
        return 0;
    };
    m.get("chunks")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter(|c| {
                    c.get("audio").and_then(Value::as_bool) == Some(true)
                        && c.get("transcribed").and_then(Value::as_bool) != Some(true)
                })
                .count() as u64
        })
        .unwrap_or(0)
}

fn missing_chunks(m: &Value) -> Value {
    json!(m
        .get("chunks")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|c| {
            c.get("audio").and_then(Value::as_bool) == Some(true)
                && c.get("transcribed").and_then(Value::as_bool) != Some(true)
        })
        .map(|c| {
            json!({
                "rec": c.get("rec").and_then(Value::as_i64).unwrap_or(1),
                "index": c.get("index").and_then(Value::as_i64).unwrap_or(0),
                "offset": crate::js::number(c.get("offset")),
                "duration": if crate::js::number(c.get("duration")) == 0.0 { 30.0 } else { crate::js::number(c.get("duration")) }
            })
        })
        .collect::<Vec<_>>())
}

/// A chunk is ready to be transcribed (transcribe.js `enqueue`).
pub fn enqueue(id: &str, entry: &Value) {
    let job = Job {
        id: id.to_owned(),
        rec: entry.get("rec").and_then(Value::as_i64).unwrap_or(1),
        index: entry.get("index").and_then(Value::as_i64).unwrap_or(0),
    };
    let data_dir = {
        let mut st = lock();
        if st.queue.iter().any(|q| job_key(q) == job_key(&job)) {
            return;
        }
        st.queue.push(job.clone());
        st.data_dir.clone()
    };
    log(
        &data_dir,
        "queued",
        Some(&job),
        &[("queue", lock().queue.len().to_string())],
    );
    let pending = pending_count(&data_dir, id);
    notify(id, json!({ "pending": pending }));
    if pending as usize > LIVE_BACKLOG && crate::recorder::is_live(id) {
        crate::recorder::set_live(false, "slow");
    }
    spawn_pump();
}

fn spawn_pump() {
    {
        let mut st = lock();
        if st.running {
            return;
        }
        st.running = true;
    }
    tokio::spawn(async move {
        pump().await;
    });
}

/// Every chunk that still has audio and no text is queued again (transcribe.js `resumePending`).
pub fn resume_pending(data_dir: &Path) {
    let list = meetings::list(data_dir);
    for n in list.as_array().cloned().unwrap_or_default() {
        let id = string(n.get("id"));
        let Some(m) = meetings::read(data_dir, &id) else {
            continue;
        };
        for c in m
            .get("chunks")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
        {
            if c.get("audio").and_then(Value::as_bool) == Some(true)
                && c.get("transcribed").and_then(Value::as_bool) != Some(true)
            {
                enqueue(&id, &c);
            }
        }
    }
}

async fn pump() {
    loop {
        let (job, data_dir) = {
            let mut st = lock();
            if st.queue.is_empty() {
                st.running = false;
                return;
            }
            (st.queue[0].clone(), st.data_dir.clone())
        };
        let wait = {
            let st = lock();
            st.pause_until - now()
        };
        if wait > 0 {
            tokio::time::sleep(std::time::Duration::from_millis(wait as u64)).await;
            log(
                &data_dir,
                "resumed",
                Some(&job),
                &[("ms", wait.to_string())],
            );
        }
        let r = handle(&data_dir, &job).await;
        let retry = r.get("retry").and_then(Value::as_bool) == Some(true);
        if retry {
            let tries = {
                let mut st = lock();
                let t = st.tries.entry(job_key(&job)).or_insert(0);
                *t += 1;
                *t
            };
            let code = string(r.get("code"));
            let error = string(r.get("error"));
            {
                let mut st = lock();
                st.health
                    .insert(job.id.clone(), (code.clone(), error.clone()));
            }
            notify_health();
            if tries >= MAX_TRIES {
                log(
                    &data_dir,
                    "gave-up",
                    Some(&job),
                    &[("code", code), ("try", tries.to_string())],
                );
                lock().queue.retain(|q| job_key(q) != job_key(&job));
            } else {
                log(
                    &data_dir,
                    "failed",
                    Some(&job),
                    &[("code", code), ("try", tries.to_string())],
                );
                let mut st = lock();
                st.pause_until = now() + crate::chain::MINUTE_MS;
            }
        } else {
            lock().queue.retain(|q| job_key(q) != job_key(&job));
        }
    }
}

fn read_wav(dir: &Path, rel: &str) -> Option<Vec<u8>> {
    if rel.is_empty() {
        return None;
    }
    std::fs::read(dir.join(rel)).ok()
}

/// One chunk: transcribe it, assemble its segments, write the meeting (transcribe.js `handle`).
async fn handle(data_dir: &Path, job: &Job) -> Value {
    let Some(m) = meetings::read(data_dir, &job.id) else {
        return json!({ "ok": true });
    };
    let chunks = m
        .get("chunks")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let Some(c) = chunks.iter().find(|c| {
        c.get("rec").and_then(Value::as_i64).unwrap_or(1) == job.rec
            && c.get("index").and_then(Value::as_i64).unwrap_or(0) == job.index
    }) else {
        return json!({ "ok": true });
    };
    if c.get("transcribed").and_then(Value::as_bool) == Some(true) {
        return json!({ "ok": true });
    }
    let dir = meetings::folder(data_dir).0.join(&job.id).join("audio");
    let has_mic = crate::js::number(c.get("micPeak")) >= SILENCE;
    let has_pc = crate::js::number(c.get("sysPeak")) >= SILENCE;
    let mic = if has_mic {
        read_wav(&dir, &string(c.get("mic")))
    } else {
        None
    };
    let pc = if has_pc {
        read_wav(&dir, &string(c.get("sys")))
    } else {
        None
    };
    let mut segments: Vec<Value> = Vec::new();
    let mut used = Value::Null;
    let mut by = Value::Null;
    let mut fallback = false;
    let mut detected = String::new();
    let mut ms = 0i64;
    if mic.is_some() || pc.is_some() {
        let t0 = now();
        let language = chunk_language(&m, c);
        let attendees = m
            .get("attendees")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let duration = crate::js::number(c.get("duration"));
        let r = crate::stt::transcribe_chunk(
            data_dir,
            mic.as_deref(),
            pc.as_deref(),
            &language,
            &attendees,
            duration,
            m.get("transcriptionModel"),
        )
        .await;
        ms = now() - t0;
        if r.get("retry").and_then(Value::as_bool) == Some(true) {
            return r;
        }
        segments = r
            .get("segments")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        used = r.get("used").cloned().unwrap_or(Value::Null);
        by = r.get("item").cloned().unwrap_or(Value::Null);
        fallback = r["fallback"] == json!(true);
        detected = string(r.get("language"));
    }
    // A silence was sent to nobody. The note keeps the place of the first model of the list for it, as the old server
    // did: "gemini" written here made a meeting kept on the computer say "Traitée chez Google".
    if used.is_null() {
        used = crate::stt::first_place(data_dir, m.get("transcriptionModel"));
    }
    // the user or another chunk may have changed the note during the call; and the end of the
    // recording writes the same note from another thread: one of them at a time, from here to the write
    let editing = meetings::editing();
    let Some(mut fresh) = meetings::read(data_dir, &job.id) else {
        return json!({ "ok": true });
    };
    let Some(fc) = fresh
        .get("chunks")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .find(|x| {
            x.get("rec").and_then(Value::as_i64).unwrap_or(1) == job.rec
                && x.get("index").and_then(Value::as_i64).unwrap_or(0) == job.index
        })
    else {
        return json!({ "ok": true });
    };
    if fc.get("transcribed").and_then(Value::as_bool) == Some(true) {
        return json!({ "ok": true });
    }
    let offset = crate::js::number(fc.get("offset"));
    let duration = if crate::js::number(fc.get("duration")) == 0.0 {
        30.0
    } else {
        crate::js::number(fc.get("duration"))
    };
    let rec_info_started = fresh
        .get("recordings")
        .and_then(Value::as_array)
        .and_then(|a| {
            a.iter()
                .find(|r| r.get("rec").and_then(Value::as_i64).unwrap_or(0) == job.rec)
        })
        .map(|r| string(r.get("startedAt")))
        .unwrap_or_default();
    let base_iso = if rec_info_started.is_empty() {
        let s = string(fresh.get("startedAt"));
        if s.is_empty() {
            string(fresh.get("createdAt"))
        } else {
            s
        }
    } else {
        rec_info_started
    };
    let base_ms = chrono::DateTime::parse_from_rfc3339(&base_iso)
        .map(|d| d.timestamp_millis())
        .unwrap_or(0);
    let hush = quiet_chunk(&fc);
    let imported = string(fresh.get("source")) == "import";
    let added: Vec<Value> = segments
        .iter()
        .filter(|s| !string(s.get("text")).trim().is_empty())
        .filter(|s| !(hush && silent_phrase(&string(s.get("text")))))
        .enumerate()
        .map(|(i, s)| {
            let me = string(s.get("track")) == "mic";
            let start = crate::js::number(s.get("start_time")).clamp(0.0, duration);
            let end = crate::js::number(s.get("end_time")).max(start).clamp(0.0, duration);
            let at_ms = base_ms + ((offset + start) * 1000.0) as i64;
            json!({
                "id": format!("{}-{}-{}", job.rec, job.index, i),
                "rec": job.rec,
                "chunk": job.index,
                "source": if me { "microphone" } else { "speaker" },
                "attribution": if me { "me" } else { "them" },
                "speaker": if me { "Moi".to_owned() } else { other_speaker(&string(s.get("speaker")), imported) },
                "start_time": ((offset + start) * 100.0).round() / 100.0,
                "end_time": ((offset + end) * 100.0).round() / 100.0,
                "at": chrono::DateTime::from_timestamp_millis(at_ms).map(|d| d.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)).unwrap_or_default(),
                "text": string(s.get("text")).trim().to_owned()
            })
        })
        .collect();
    let transcript = fresh
        .get("transcript")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let others: Vec<Value> = transcript
        .iter()
        .filter(|s| {
            !(s.get("rec").and_then(Value::as_i64).unwrap_or(0) == job.rec
                && s.get("chunk").and_then(Value::as_i64).unwrap_or(0) == job.index)
        })
        .cloned()
        .collect();
    let kept = drop_overlapped(&others, &added, &fc);
    let mut merged: Vec<Value> = others.into_iter().chain(kept).collect();
    merged.sort_by_key(|s| string(s.get("at")));
    fresh["transcript"] = json!(merged);
    // mark the chunk transcribed
    if let Some(arr) = fresh.get_mut("chunks").and_then(Value::as_array_mut) {
        if let Some(x) = arr.iter_mut().find(|x| {
            x.get("rec").and_then(Value::as_i64).unwrap_or(1) == job.rec
                && x.get("index").and_then(Value::as_i64).unwrap_or(0) == job.index
        }) {
            x["transcribed"] = json!(true);
            x["transcribedAt"] = json!(meetings::now_iso());
            if mic.is_some() || pc.is_some() {
                x["transcribeMs"] = json!(ms);
            }
            if !detected.is_empty() && !added.is_empty() {
                x["lang"] = json!(detected);
            }
            if !has_mic && !has_pc {
                x["silent"] = json!(true);
            }
            let engine = used
                .get("engine")
                .map(|e| string(Some(e)))
                .unwrap_or_else(|| "gemini".to_owned());
            x["engine"] = json!(engine);
        }
    }
    let engine = used
        .get("engine")
        .map(|e| string(Some(e)))
        .unwrap_or_else(|| "gemini".to_owned());
    let mut engines: Vec<Value> = fresh
        .get("engines")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if !engines.iter().any(|e| string(Some(e)) == engine) {
        engines.push(json!(engine));
    }
    fresh["engines"] = json!(engines);
    // the model that did the last chunk (#758); a silent one asked nobody
    if !by.is_null() {
        fresh["transcribedBy"] = by;
        fresh["transcriptionFallback"] = json!(fallback);
    }
    let host = used
        .get("host")
        .map(|h| string(Some(h)))
        .unwrap_or_default();
    if !host.is_empty() {
        let mut hosts: Vec<Value> = fresh
            .get("engineHosts")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        if !hosts.iter().any(|h| string(Some(h)) == host) {
            hosts.push(json!(host));
        }
        fresh["engineHosts"] = json!(hosts);
    }
    cleanup_audio(data_dir, &mut fresh, job.rec, job.index);
    let final_ = final_pass(&mut fresh);
    if !final_ {
        let limit = covered_until(&fresh, job.rec);
        if limit > 0.0 {
            let stitched = stitch_segments(&fresh, Some(limit));
            fresh["transcript"] = json!(stitched);
        }
    }
    meetings::write(data_dir, &fresh);
    drop(editing);
    if lock().health.remove(&job.id).is_some() {
        notify_health();
    }
    let lv = crate::stt_live::view(&job.id);
    let mut payload = json!({
        "segments": fresh.get("transcript").cloned().unwrap_or_else(|| json!([])),
        "pending": pending_count(data_dir, &job.id),
        "missing": missing_chunks(&fresh),
        "error": "",
        "errorCode": ""
    });
    for key in [
        "transcribedBy",
        "transcriptionFallback",
        "engines",
        "engineHosts",
    ] {
        if let Some(v) = fresh.get(key) {
            payload[key] = v.clone();
        }
    }
    if !lv.is_null() {
        payload["live"] = lv;
    }
    notify(&job.id, payload);
    if final_ {
        fix_meeting_pass(data_dir, &job.id).await;
    }
    json!({ "ok": true })
}

/// A chunk's turn in the queue, for the tests of the recorder that end a recording at the same time.
#[cfg(test)]
pub(crate) async fn handle_chunk(data_dir: &Path, id: &str, entry: &Value) {
    let job = Job {
        id: id.to_owned(),
        rec: entry.get("rec").and_then(Value::as_i64).unwrap_or(1),
        index: entry.get("index").and_then(Value::as_i64).unwrap_or(0),
    };
    handle(data_dir, &job).await;
}

/// The name of a voice heard on the PC track; an imported file has a single track, nobody is "the others" (#647).
fn other_speaker(sp: &str, imported: bool) -> String {
    if sp.is_empty() || (imported && sp == "Les autres") {
        return if imported { "Locuteur" } else { "Les autres" }.to_owned();
    }
    sp.chars().take(60).collect()
}

fn quiet_chunk(c: &Value) -> bool {
    crate::js::number(c.get("micPeak")).max(crate::js::number(c.get("sysPeak"))) < IDLE_PEAK
}

fn silent_phrase(text: &str) -> bool {
    crate::regex_once::optional_regex(
        r"(?i)^(merci( beaucoup| à (tous|vous))?|au revoir|bonne (journée|soirée)|à bientôt|n'hésitez pas à .*|.*(partager cette vidéo|abonnez-vous|vos amis).*|thank you( very much)?|bye)[\s.!…]*$",
    )
    .unwrap()
    .is_match(text.trim())
}

pub(crate) fn covered_until(m: &Value, rec: i64) -> f64 {
    let mut chunks: Vec<Value> = m
        .get("chunks")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|c| c.get("rec").and_then(Value::as_i64).unwrap_or(1) == rec)
        .collect();
    chunks.sort_by_key(|c| c.get("index").and_then(Value::as_i64).unwrap_or(0));
    let mut end = 0.0f64;
    for c in chunks {
        if c.get("audio").and_then(Value::as_bool) == Some(true)
            && c.get("transcribed").and_then(Value::as_bool) != Some(true)
        {
            break;
        }
        end = end.max(crate::js::number(c.get("offset")) + crate::js::number(c.get("duration")));
    }
    end
}

/// Consecutive segments of the same speaker, less than 3 s apart, become one block (transcribe.js `stitchSegments`).
fn stitch_segments(m: &Value, limit: Option<f64>) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    for s in m
        .get("transcript")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
    {
        let start = crate::js::number(s.get("start_time"));
        let merge = {
            let p = out.last();
            match (limit, p) {
                (_, None) => false,
                (Some(l), Some(_)) if start >= l => false,
                (_, Some(p)) => {
                    string(p.get("speaker")) == string(s.get("speaker"))
                        && string(p.get("attribution")) == string(s.get("attribution"))
                        && p.get("rec").and_then(Value::as_i64).unwrap_or(1)
                            == s.get("rec").and_then(Value::as_i64).unwrap_or(1)
                        && start - crate::js::number(p.get("end_time")) < 3.0
                        && (string(p.get("text")).chars().count()
                            + string(s.get("text")).chars().count())
                            < 1200
                }
            }
        };
        if merge {
            if let Some(p) = out.last_mut() {
                let text = format!("{} {}", string(p.get("text")), string(s.get("text")));
                p["text"] = json!(text);
                let end =
                    crate::js::number(p.get("end_time")).max(crate::js::number(s.get("end_time")));
                p["end_time"] = json!(end);
            }
        } else {
            out.push(s);
        }
    }
    out
}

fn final_pass(m: &mut Value) -> bool {
    let done = string(m.get("status")) == "enregistrée"
        && m.get("chunks")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter().all(|c| {
                    c.get("transcribed").and_then(Value::as_bool) == Some(true)
                        || c.get("audio").and_then(Value::as_bool) != Some(true)
                })
            })
            .unwrap_or(false);
    if !done || m.get("transcriptFinal").and_then(Value::as_bool) == Some(true) {
        return false;
    }
    let stitched = stitch_segments(m, None);
    m["transcript"] = json!(stitched);
    m["transcriptFinal"] = json!(true);
    true
}

fn overlap_words(text: &str) -> Vec<String> {
    let lower = text.to_lowercase();
    let stripped = crate::regex_once::optional_regex(r"[^a-z0-9 ]")
        .unwrap()
        .replace_all(&lower, " ")
        .to_string();
    stripped
        .split_whitespace()
        .filter(|w| w.len() > 2)
        .map(str::to_owned)
        .collect()
}

/// Drops the segments of the shared window that only repeat the previous chunk (transcribe.js `dropOverlapped`).
fn drop_overlapped(existing: &[Value], added: &[Value], fc: &Value) -> Vec<Value> {
    let overlap = crate::js::number(fc.get("overlap"));
    if overlap <= 0.0 {
        return added.to_vec();
    }
    let offset = crate::js::number(fc.get("offset"));
    let zone_end = offset + overlap + 0.5;
    let prev: Vec<&Value> = existing
        .iter()
        .filter(|s| {
            s.get("rec").and_then(Value::as_i64).unwrap_or(1)
                == fc.get("rec").and_then(Value::as_i64).unwrap_or(1)
                && s.get("chunk").and_then(Value::as_i64).unwrap_or(0)
                    < fc.get("index").and_then(Value::as_i64).unwrap_or(0)
                && crate::js::number(s.get("end_time")) > offset - 1.0
                && crate::js::number(s.get("start_time")) < zone_end
        })
        .collect();
    if prev.is_empty() {
        return added.to_vec();
    }
    added
        .iter()
        .filter(|a| {
            if crate::js::number(a.get("start_time")) >= zone_end {
                return true;
            }
            let aw = overlap_words(&string(a.get("text")));
            if aw.is_empty() {
                return true;
            }
            !prev.iter().any(|p| {
                if crate::js::number(p.get("end_time"))
                    < crate::js::number(a.get("start_time")) - 1.0
                    || crate::js::number(p.get("start_time"))
                        > crate::js::number(a.get("end_time")) + 1.0
                {
                    return false;
                }
                let pw: std::collections::HashSet<String> =
                    overlap_words(&string(p.get("text"))).into_iter().collect();
                aw.iter().filter(|w| pw.contains(*w)).count() as f64 / aw.len() as f64
                    >= OVERLAP_MATCH
            })
        })
        .cloned()
        .collect()
}

fn cleanup_audio(data_dir: &Path, m: &mut Value, rec: i64, index: i64) {
    let dir = meetings::folder(data_dir)
        .0
        .join(string(m.get("id")))
        .join("audio");
    if let Some(arr) = m.get_mut("chunks").and_then(Value::as_array_mut) {
        if let Some(c) = arr.iter_mut().find(|c| {
            c.get("rec").and_then(Value::as_i64).unwrap_or(1) == rec
                && c.get("index").and_then(Value::as_i64).unwrap_or(0) == index
        }) {
            for key in ["mic", "sys"] {
                let rel = string(c.get(key));
                if !rel.is_empty() {
                    let _ = std::fs::remove_file(dir.join(&rel));
                }
            }
            c["audio"] = json!(false);
            c["mic"] = Value::Null;
            c["sys"] = Value::Null;
        }
    }
    if string(m.get("status")) != "enregistrement" {
        prune_audio_dirs(&dir);
    }
}

fn prune_audio_dirs(dir: &Path) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut empty = true;
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            if std::fs::read_dir(&p)
                .map(|d| d.count() == 0)
                .unwrap_or(false)
            {
                let _ = std::fs::remove_dir(&p);
            } else {
                empty = false;
            }
        } else {
            empty = false;
        }
    }
    if empty {
        let _ = std::fs::remove_dir(dir);
    }
}

/// The language to send a chunk with (#412, transcribe.js `chunkLanguage`).
fn chunk_language(m: &Value, c: &Value) -> String {
    let set = {
        let data_dir = lock().data_dir.clone();
        string(crate::settings::read_settings(&data_dir).get("meetingLanguage"))
    };
    let set = if set.is_empty() {
        "auto".to_owned()
    } else {
        set
    };
    if set != "auto" {
        return set;
    }
    let weak = crate::js::number(c.get("micPeak")).max(crate::js::number(c.get("sysPeak")))
        < QUIET_PEAK
        || crate::js::number(c.get("duration")) < SHORT_CHUNK;
    if weak {
        let dom = dominant_language(m);
        if !dom.is_empty() {
            return dom;
        }
    }
    "auto".to_owned()
}

fn dominant_language(m: &Value) -> String {
    let mut count: HashMap<String, u32> = HashMap::new();
    let mut n = 0u32;
    for c in m
        .get("chunks")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
    {
        let lang = string(c.get("lang"));
        if !lang.is_empty() {
            *count.entry(lang).or_insert(0) += 1;
            n += 1;
        }
    }
    let mut entries: Vec<(String, u32)> = count.into_iter().collect();
    entries.sort_by_key(|e| std::cmp::Reverse(e.1));
    match entries.first() {
        Some((best, k)) if n >= 2 && *k * 3 >= n * 2 => best.clone(),
        _ => String::new(),
    }
}

/// The recording ended (transcribe.js `onRecordingEnded`). The caller holds `meetings::editing()`.
pub fn on_recording_ended(id: &str) {
    let data_dir = lock().data_dir.clone();
    let Some(mut m) = meetings::read(&data_dir, id) else {
        return;
    };
    m["transcriptFinal"] = json!(false);
    let dir = meetings::folder(&data_dir).0.join(id).join("audio");
    prune_audio_dirs(&dir);
    let final_ = final_pass(&mut m);
    meetings::write(&data_dir, &m);
    if final_ {
        notify(
            id,
            json!({ "segments": m.get("transcript").cloned().unwrap_or_else(|| json!([])), "pending": 0, "missing": [], "error": "" }),
        );
        let dir2 = data_dir.clone();
        let id2 = id.to_owned();
        tokio::spawn(async move {
            fix_meeting_pass(&dir2, &id2).await;
        });
    }
}

/// "Réessayer": forget the pause and queue every chunk that still has audio (transcribe.js `retry`).
pub fn retry(id: &str) -> usize {
    let data_dir = {
        let mut st = lock();
        st.pause_until = 0;
        st.data_dir.clone()
    };
    let ids: Vec<String> = if id.is_empty() {
        meetings::list(&data_dir)
            .as_array()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .map(|n| string(n.get("id")))
            .collect()
    } else {
        vec![id.to_owned()]
    };
    let mut count = 0;
    for mid in ids {
        let Some(m) = meetings::read(&data_dir, &mid) else {
            continue;
        };
        for c in m
            .get("chunks")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
        {
            if c.get("audio").and_then(Value::as_bool) != Some(true)
                || c.get("transcribed").and_then(Value::as_bool) == Some(true)
            {
                continue;
            }
            let job = Job {
                id: mid.clone(),
                rec: c.get("rec").and_then(Value::as_i64).unwrap_or(1),
                index: c.get("index").and_then(Value::as_i64).unwrap_or(0),
            };
            {
                let mut st = lock();
                st.tries.remove(&job_key(&job));
                if !st.queue.iter().any(|q| job_key(q) == job_key(&job)) {
                    st.queue.push(job);
                }
            }
            count += 1;
        }
    }
    if count > 0 {
        spawn_pump();
        notify_health();
    }
    count
}
// ---- the AI clean-up of the transcript at the end of a meeting (#363) ----

fn fix_batches(transcript: &[Value]) -> Vec<Vec<Value>> {
    let mut batches: Vec<Vec<Value>> = Vec::new();
    let mut batch: Vec<Value> = Vec::new();
    let mut chars = 0usize;
    for s in transcript {
        batch.push(s.clone());
        chars += string(s.get("text")).chars().count();
        if chars >= FIX_BATCH_CHARS {
            batches.push(std::mem::take(&mut batch));
            chars = 0;
        }
    }
    if !batch.is_empty() {
        batches.push(batch);
    }
    batches
}

fn fix_user_prompt(m: &Value, batch: &[Value], all: &[Value]) -> String {
    let at = |s: &Value| json!({ "i": string(s.get("id")), "speaker": string(s.get("speaker")), "text": string(s.get("text")) });
    let k0 = all
        .iter()
        .position(|s| s.get("id") == batch[0].get("id"))
        .unwrap_or(0);
    let k1 = all
        .iter()
        .position(|s| s.get("id") == batch[batch.len() - 1].get("id"))
        .unwrap_or(0);
    let mut context: Vec<Value> = all[k0.saturating_sub(FIX_CONTEXT)..k0]
        .iter()
        .map(at)
        .collect();
    context.extend(
        all[(k1 + 1).min(all.len())..(k1 + 1 + FIX_CONTEXT).min(all.len())]
            .iter()
            .map(at),
    );
    let who: Vec<String> = m
        .get("attendees")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|a| {
            if a.is_string() {
                string(Some(a))
            } else {
                let n = string(a.get("name"));
                if n.is_empty() {
                    string(a.get("email"))
                } else {
                    n
                }
            }
        })
        .filter(|s| !s.is_empty())
        .collect();
    let hint = {
        let data_dir = lock().data_dir.clone();
        crate::dictionary::Dictionary::read(&data_dir).words_hint()
    };
    let mut lines: Vec<String> = vec![format!("RÉUNION : {}", {
        let t = string(m.get("title"));
        if t.is_empty() {
            "sans titre".to_owned()
        } else {
            t
        }
    })];
    if !who.is_empty() {
        lines.push(format!("PARTICIPANTS : {}", who.join(", ")));
    }
    let notes = string(m.get("notes"));
    if !notes.is_empty() {
        lines.push(format!(
            "NOTES PRISES PENDANT LA RÉUNION :\n{}",
            notes.chars().take(2000).collect::<String>()
        ));
    }
    if !hint.is_empty() {
        lines.push(format!("VOCABULAIRE : {hint}"));
    }
    lines.push(String::new());
    lines.push(
        "Segments voisins, pour le contexte seulement (ne pas les corriger, ne pas les renvoyer) :"
            .to_owned(),
    );
    lines.push(serde_json::to_string(&context).unwrap_or_default());
    lines.push(String::new());
    lines.push("Segments à corriger, avec leur id :".to_owned());
    lines
        .push(serde_json::to_string(&batch.iter().map(at).collect::<Vec<_>>()).unwrap_or_default());
    lines.join("\n")
}

fn parse_fixes(raw: &str) -> Option<HashMap<String, String>> {
    let t = crate::regex_once::optional_regex(r"(?i)```(?:json)?")
        .unwrap()
        .replace_all(raw, "")
        .to_string();
    let at = t.find('[')?;
    let end = t.rfind(']')?;
    if end <= at {
        return None;
    }
    let list: Vec<Value> = serde_json::from_str(&t[at..=end]).ok()?;
    let mut out = HashMap::new();
    for c in list {
        let i = string(c.get("i"));
        if !i.is_empty() {
            if let Some(text) = c.get("text").and_then(Value::as_str) {
                out.insert(i, text.to_owned());
            }
        }
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

fn filler_only(text: &str) -> bool {
    let cleaned = crate::regex_once::optional_regex(r#"[.,;:!?…«»"'\u2019()\-\u2013\u2014]"#)
        .unwrap()
        .replace_all(text, " ")
        .to_string();
    let words: Vec<String> = cleaned
        .to_lowercase()
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    if words.is_empty() {
        return true;
    }
    let filler = crate::regex_once::optional_regex(
        r"(?i)^(?:euh+|heu+|hum+|hm+|mm+h*|ben|bah|ah+|oh+|eh+|uh+|um+|erm+|hmm+)$",
    )
    .unwrap();
    words.iter().all(|w| filler.is_match(w))
}

fn apply_fixes(transcript: &mut Vec<Value>, fixes: &HashMap<String, String>) -> usize {
    let mut n = 0;
    let mut k = transcript.len();
    while k > 0 {
        k -= 1;
        let s = &transcript[k];
        let Some(t) = fixes.get(&string(s.get("id"))) else {
            continue;
        };
        let v = t.trim();
        if v.is_empty() {
            if filler_only(&string(s.get("text"))) {
                transcript.remove(k);
                n += 1;
            }
            continue;
        }
        let old_len = string(s.get("text")).chars().count();
        if v.chars().count() <= old_len * 3 + 200 {
            if v != string(s.get("text")) {
                n += 1;
            }
            transcript[k]["text"] = json!(v);
        }
    }
    n
}

async fn fix_meeting_pass(data_dir: &Path, id: &str) {
    let Some(m) = meetings::read(data_dir, id) else {
        return;
    };
    let settings = crate::settings::read_settings(data_dir);
    let enabled = settings
        .get("prompts")
        .and_then(|p| p.get("cleanMeeting"))
        .map(|v| v.as_bool() != Some(false))
        .unwrap_or(true);
    let ready = m.get("transcriptFinal").and_then(Value::as_bool) == Some(true)
        && m.get("transcript")
            .and_then(Value::as_array)
            .map(|a| !a.is_empty())
            .unwrap_or(false)
        && m.get("transcriptFixed").and_then(Value::as_bool) != Some(true)
        && enabled;
    if !ready {
        return;
    }
    let t0 = now();
    let transcript: Vec<Value> = m
        .get("transcript")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let raw = transcript.clone();
    let batches = fix_batches(&transcript);
    let prompts = settings
        .get("prompts")
        .cloned()
        .unwrap_or_else(|| json!({}));
    let system = format!(
        "{}\n\nSORTIE : renvoie UNIQUEMENT un JSON : [{{\"i\": \"id du segment\", \"text\": \"texte corrigé\"}}]. Aucun texte hors du JSON.",
        crate::prompts::meeting_text(Some(&prompts)).trim()
    );
    let mut fixes: HashMap<String, String> = HashMap::new();
    for (b, batch) in batches.iter().enumerate() {
        let user = fix_user_prompt(&m, batch, &transcript);
        let answer =
            crate::dialogue::complete(data_dir, "reunion", &system, &user, 12000, 300_000).await;
        let Some(answer) = answer else {
            log(
                data_dir,
                "fix-failed",
                None,
                &[
                    ("id", id.to_owned()),
                    ("batch", (b + 1).to_string()),
                    ("of", batches.len().to_string()),
                ],
            );
            return;
        };
        match parse_fixes(&answer) {
            Some(got) => {
                for (k, v) in got {
                    fixes.insert(k, v);
                }
            }
            None => {
                log(
                    data_dir,
                    "fix-failed",
                    None,
                    &[
                        ("id", id.to_owned()),
                        ("batch", (b + 1).to_string()),
                        ("of", batches.len().to_string()),
                    ],
                );
                return;
            }
        }
    }
    let editing = meetings::editing();
    // deleted meanwhile: it does not come back
    let Some(mut fresh) = meetings::read(data_dir, id) else {
        return;
    };
    let mut transcript: Vec<Value> = fresh
        .get("transcript")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    fresh["transcriptRaw"] = json!(raw);
    let changed = apply_fixes(&mut transcript, &fixes);
    fresh["transcript"] = json!(transcript);
    fresh["transcriptFixed"] = json!(true);
    fresh["transcriptFixedAt"] = json!(meetings::now_iso());
    meetings::write(data_dir, &fresh);
    drop(editing);
    log(
        data_dir,
        "fix-done",
        None,
        &[
            ("id", id.to_owned()),
            ("batches", batches.len().to_string()),
            ("changed", changed.to_string()),
            ("ms", (now() - t0).to_string()),
        ],
    );
    notify(
        id,
        json!({ "segments": fresh.get("transcript").cloned().unwrap_or_else(|| json!([])) }),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A note with one chunk where nobody spoke, transcribed with the list `chain`: what the note keeps of it.
    fn after_a_silence(chain: Value, chosen: Option<Value>) -> Value {
        let dir = tempfile::tempdir().unwrap();
        crate::settings::save_settings(
            dir.path(),
            &json!({ "chains": { "transcription": chain } }),
        );
        let id = "2026-12-25-1000-silence";
        let mut m = json!({
            "id": id, "title": "Silence", "createdAt": "2026-12-25T10:00:00.000Z", "status": "en cours",
            "chunks": [{ "rec": 1, "index": 0, "offset": 0, "duration": 30, "micPeak": 0, "sysPeak": 0, "audio": true }],
            "transcript": []
        });
        if let Some(c) = chosen {
            m["transcriptionModel"] = c;
        }
        meetings::write(dir.path(), &m);
        let job = Job {
            id: id.to_owned(),
            rec: 1,
            index: 0,
        };
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(handle(dir.path(), &job));
        meetings::read(dir.path(), id).unwrap()
    }

    // The privacy badge shows the worst place of `engines`. A silence is sent to nobody: it takes the place of the
    // first model of the list, as the old server did, and never "gemini" for a meeting kept on the computer.
    #[test]
    fn a_silence_is_not_said_to_be_googles() {
        let m = after_a_silence(json!([{ "provider": "local", "model": "small" }]), None);
        assert_eq!(m["chunks"][0]["silent"], true);
        assert_eq!(m["chunks"][0]["engine"], "local");
        assert_eq!(m["engines"], json!(["local"]));
        assert!(m.get("engineHosts").is_none());
    }

    #[test]
    fn a_silence_takes_the_place_of_the_service_of_the_list() {
        let scaleway = json!({ "provider": "custom", "model": "whisper-large-v3", "baseUrl": "https://api.scaleway.ai/v1" });
        let m = after_a_silence(json!([scaleway]), None);
        assert_eq!(m["engines"], json!(["openai"]));
        assert_eq!(m["engineHosts"], json!(["api.scaleway.ai"]));
        // the model picked for this meeting comes first (#758)
        let m = after_a_silence(
            json!([{ "provider": "gemini", "model": "gemini-2.5-flash" }, { "provider": "local", "model": "small" }]),
            Some(json!({ "provider": "local", "model": "small" })),
        );
        assert_eq!(m["engines"], json!(["local"]));
        // nothing chosen yet: Gemini, the default of a new install
        let m = after_a_silence(
            json!([{ "provider": "gemini", "model": "gemini-2.5-flash" }]),
            None,
        );
        assert_eq!(m["engines"], json!(["gemini"]));
    }

    #[test]
    fn stitches_consecutive_segments() {
        let m = json!({ "transcript": [
            { "rec": 1, "speaker": "Moi", "attribution": "me", "start_time": 0.0, "end_time": 2.0, "text": "Bonjour" },
            { "rec": 1, "speaker": "Moi", "attribution": "me", "start_time": 2.5, "end_time": 4.0, "text": "à tous" },
            { "rec": 1, "speaker": "Les autres", "attribution": "them", "start_time": 5.0, "end_time": 6.0, "text": "Salut" }
        ]});
        let out = stitch_segments(&m, None);
        assert_eq!(out.len(), 2);
        assert_eq!(string(out[0].get("text")), "Bonjour à tous");
        assert_eq!(crate::js::number(out[0].get("end_time")), 4.0);
    }

    #[test]
    fn drops_the_overlapped_segments() {
        let existing = vec![
            json!({ "rec": 1, "chunk": 0, "start_time": 0.0, "end_time": 3.0, "text": "le budget de cette année" }),
        ];
        let added = vec![
            json!({ "start_time": 1.0, "end_time": 3.5, "text": "le budget de cette année" }),
            json!({ "start_time": 3.5, "end_time": 6.0, "text": "une autre phrase différente" }),
        ];
        let fc = json!({ "rec": 1, "index": 1, "offset": 0.0, "overlap": 2.0 });
        let kept = drop_overlapped(&existing, &added, &fc);
        assert_eq!(kept.len(), 1);
        assert_eq!(string(kept[0].get("text")), "une autre phrase différente");
    }

    #[test]
    fn names_the_voices_of_an_imported_file() {
        assert_eq!(other_speaker("", false), "Les autres");
        assert_eq!(other_speaker("", true), "Locuteur");
        assert_eq!(other_speaker("Les autres", true), "Locuteur");
        assert_eq!(other_speaker("Interlocuteur 2", true), "Interlocuteur 2");
    }

    #[test]
    fn parses_the_fixes() {
        let raw = "Voici :\n```json\n[{\"i\": \"1-0-0\", \"text\": \"Corrigé\"}]\n```";
        let fixes = parse_fixes(raw).unwrap();
        assert_eq!(fixes.get("1-0-0").unwrap(), "Corrigé");
        assert!(parse_fixes("rien").is_none());
    }
}
