// Recording a meeting, the way recorder.js does it: the desktop host stands in for Nemos.exe. It
// listens to the server's `/api/recorder/events` for the start/stop/chunking commands, captures both
// tracks (audio.rs), writes 16 kHz mono WAV pairs, and posts each chunk to `/api/recorder/chunk`.
// The audio stays on this computer: the server is the one that transcribes it.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::audio::{Capture, RATE};

/// The last seconds of a chunk are written again at the head of the next one (#363).
const OVERLAP_SECONDS: f64 = 1.5;
const TAIL_SAMPLES: usize = (RATE as f64 * OVERLAP_SECONDS) as usize;
const LIVE_SECONDS: f64 = 10.0;

struct Session {
    id: String,
    dir: PathBuf,
    index: u64,
    chunk_start: f64,
    t0: Instant,
    mic: Option<Capture>,
    sys: Option<Capture>,
    live: bool,
    /// What the two tracks captured since the last chunk.
    mic_now: Vec<i16>,
    sys_now: Vec<i16>,
    /// The live stream (#159): the audio is also posted to the server every 250 ms.
    stream: bool,
    /// Samples of the current chunk already sent, and since the start.
    stream_pos: usize,
    stream_at: i64,
    mic_tail: Vec<i16>,
    sys_tail: Vec<i16>,
    chunk_seconds: f64,
    stopping: bool,
}

impl Session {
    /// Takes in what was captured since the last call; the length of the current chunk.
    fn pull(&mut self) -> usize {
        self.mic_now
            .extend(self.mic.as_ref().map(|m| m.take()).unwrap_or_default());
        self.sys_now
            .extend(self.sys.as_ref().map(|m| m.take()).unwrap_or_default());
        self.mic_now.len().max(self.sys_now.len())
    }

    /// Starts sending from now, so a stream switched on in the middle of a chunk sends no old audio.
    fn stream_from_now(&mut self, on: bool) {
        self.stream_pos = self.pull();
        self.stream_at = (self.chunk_start * RATE as f64).round() as i64 + self.stream_pos as i64;
        self.stream = on;
    }

    /// The new audio: where it starts, then the mic samples and the computer's, silence where one is missing.
    fn take_stream(&mut self) -> Option<(i64, Vec<u8>)> {
        let n = (self.pull() - self.stream_pos).min(RATE as usize * 5);
        if !self.stream || n == 0 {
            return None;
        }
        let from = self.stream_pos;
        let body = [&self.mic_now, &self.sys_now]
            .into_iter()
            .flat_map(|t| (from..from + n).map(|i| t.get(i).copied().unwrap_or(0)))
            .flat_map(i16::to_le_bytes)
            .collect();
        let at = self.stream_at;
        self.stream_pos += n;
        self.stream_at += n as i64;
        Some((at, body))
    }
}

fn session() -> &'static Mutex<Option<Session>> {
    static S: Mutex<Option<Session>> = Mutex::new(None);
    &S
}

fn lock() -> std::sync::MutexGuard<'static, Option<Session>> {
    session().lock().unwrap_or_else(|e| e.into_inner())
}

fn elapsed(s: &Session) -> f64 {
    s.t0.elapsed().as_secs_f64()
}

/// A meeting is being recorded.
pub fn active() -> bool {
    lock().is_some()
}

/// Quitting: the last piece of a recording is written and handed to the server first.
pub async fn finish() {
    let Some(port) = *PORT.lock().unwrap_or_else(|e| e.into_inner()) else {
        return;
    };
    if active() {
        stop(&reqwest::Client::new(), port).await;
        // the last piece is posted in the background
        tokio::time::sleep(Duration::from_millis(700)).await;
    }
}

static PORT: Mutex<Option<u16>> = Mutex::new(None);

/// Starts the recorder: it listens for the server's commands and answers them.
pub fn spawn(app: tauri::AppHandle, port: u16) {
    *PORT.lock().unwrap_or_else(|e| e.into_inner()) = Some(port);
    tauri::async_runtime::spawn(async move {
        let client = reqwest::Client::new();
        let url = format!("http://127.0.0.1:{port}/api/recorder/events");
        loop {
            if let Ok(resp) = client.get(&url).send().await {
                if resp.status().is_success() {
                    let mut resp = resp;
                    let mut buf = String::new();
                    while let Ok(Some(c)) = resp.chunk().await {
                        buf += &String::from_utf8_lossy(&c);
                        let mut parts: Vec<String> = buf.split('\n').map(str::to_owned).collect();
                        buf = parts.pop().unwrap_or_default();
                        for l in parts {
                            let Some(data) = l.strip_prefix("data: ") else {
                                continue;
                            };
                            let Ok(msg) = serde_json::from_str::<Value>(data) else {
                                continue;
                            };
                            handle(&app, &client, port, &msg).await;
                        }
                    }
                }
            }
            tokio::time::sleep(Duration::from_millis(1000)).await;
        }
    });
}

async fn handle(app: &tauri::AppHandle, client: &reqwest::Client, port: u16, msg: &Value) {
    let cmd = msg.get("cmd").and_then(Value::as_str).unwrap_or("");
    match cmd {
        "start" => {
            let id = msg
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let dir = msg
                .get("dir")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let live = msg.get("live").and_then(Value::as_bool) == Some(true);
            let stream = msg.get("stream").and_then(Value::as_bool) == Some(true);
            start(client, port, id, dir, live, stream);
        }
        "stop" => stop(client, port).await,
        "discard" => discard(msg.get("id").and_then(Value::as_str).unwrap_or("")),
        "chunking" => {
            if let Some(s) = lock().as_mut() {
                s.live = msg.get("live").and_then(Value::as_bool) == Some(true);
            }
        }
        "stream" => {
            let on = msg.get("on").and_then(Value::as_bool) == Some(true);
            if let Some(s) = lock().as_mut().filter(|s| s.stream != on) {
                s.stream_from_now(on);
            }
        }
        _ => crate::ui::command(app, cmd, msg),
    }
}

fn start(client: &reqwest::Client, port: u16, id: String, dir: String, live: bool, stream: bool) {
    {
        let mut g = lock();
        if let Some(old) = g.take() {
            close(&old);
        }
    }
    if id.is_empty() || dir.is_empty() {
        return;
    }
    let dir = PathBuf::from(dir);
    let _ = std::fs::create_dir_all(&dir);
    let s = Session {
        id,
        dir,
        index: 1,
        chunk_start: 0.0,
        t0: Instant::now(),
        mic: crate::audio::start("mic"),
        sys: crate::audio::start("sys"),
        live,
        mic_now: Vec::new(),
        sys_now: Vec::new(),
        stream,
        stream_pos: 0,
        stream_at: 0,
        mic_tail: Vec::new(),
        sys_tail: Vec::new(),
        chunk_seconds: 60.0,
        stopping: false,
    };
    let live_flag = s.live;
    *lock() = Some(s);
    // one tick every 250 ms: the status, then a chunk when the length is reached
    let client = client.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_millis(250)).await;
            let (send_chunk, finished, live_audio) = {
                let mut g = lock();
                let Some(s) = g.as_mut() else {
                    break;
                };
                let live_audio = s.take_stream().map(|(at, body)| (s.id.clone(), at, body));
                let limit = if s.live {
                    s.chunk_seconds.min(LIVE_SECONDS)
                } else {
                    s.chunk_seconds
                };
                (
                    !s.stopping && elapsed(s) - s.chunk_start >= limit,
                    s.stopping,
                    live_audio,
                )
            };
            if let Some((id, at, body)) = live_audio {
                // one at a time: the pieces must arrive in order; a lost one only costs a moment of live text
                let url = format!("http://127.0.0.1:{port}/api/recorder/pcm?id={id}&at={at}");
                let _ = client
                    .post(url)
                    .timeout(Duration::from_secs(2))
                    .body(body)
                    .send()
                    .await;
            }
            send_status(&client, port).await;
            if send_chunk {
                flush(&client, port, false).await;
            }
            if finished {
                break;
            }
        }
        let _ = live_flag;
    });
}

/// The note was deleted (#771): the microphone is closed, and nothing more is written or sent.
fn discard(id: &str) {
    let mut g = lock();
    if g.as_ref().is_some_and(|s| s.id == id) {
        if let Some(s) = g.take() {
            close(&s);
        }
    }
}

fn close(s: &Session) {
    for track in [&s.mic, &s.sys].into_iter().flatten() {
        track.stop();
    }
}

async fn stop(client: &reqwest::Client, port: u16) {
    {
        let mut g = lock();
        let Some(s) = g.as_mut() else {
            return;
        };
        if s.stopping {
            return;
        }
        s.stopping = true;
        close(s);
    }
    // let the recorders hand over what they still hold before writing the last chunk
    tokio::time::sleep(Duration::from_millis(300)).await;
    flush(client, port, true).await;
    send_status_stopped(client, port).await;
    *lock() = None;
}

fn post(client: &reqwest::Client, port: u16, path: &str, body: Value) {
    let url = format!("http://127.0.0.1:{port}{path}");
    let client = client.clone();
    tauri::async_runtime::spawn(async move {
        let _ = client.post(&url).json(&body).send().await;
    });
}

/// Without any recorder for a track, how to get one.
fn track_error(track: &Option<Capture>) -> String {
    track
        .as_ref()
        .map_or_else(nemos_core::recorder::unavailable_message, Capture::error)
}

async fn send_status(client: &reqwest::Client, port: u16) {
    let body = {
        let g = lock();
        let Some(s) = g.as_ref() else {
            return;
        };
        json!({
            "id": s.id,
            "recording": true,
            "mic": round3(s.mic.as_ref().map(|m| m.level()).unwrap_or(0.0)),
            "sys": round3(s.sys.as_ref().map(|m| m.level()).unwrap_or(0.0)),
            "elapsed": round1(elapsed(s)),
            "micError": track_error(&s.mic),
            "sysError": track_error(&s.sys),
        })
    };
    post(client, port, "/api/recorder/status", body);
}

async fn send_status_stopped(client: &reqwest::Client, port: u16) {
    let body = {
        let g = lock();
        let Some(s) = g.as_ref() else {
            return;
        };
        json!({
            "id": s.id,
            "recording": false,
            "mic": 0.0,
            "sys": 0.0,
            "elapsed": round1(elapsed(s)),
            "micError": track_error(&s.mic),
            "sysError": track_error(&s.sys),
        })
    };
    post(client, port, "/api/recorder/status", body);
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}
fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn rms(samples: &[i16]) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum: f64 = samples
        .iter()
        .map(|s| {
            let v = *s as f64 / 32768.0;
            v * v
        })
        .sum();
    (sum / samples.len() as f64).sqrt()
}

/// Writes a 16 kHz mono 16-bit WAV (recorder.js `writeWav`).
fn write_wav(file: &Path, pcm: &[i16], len: usize) {
    let mut out = Vec::with_capacity(44 + len * 2);
    let data_len = (len * 2) as u32;
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&RATE.to_le_bytes());
    out.extend_from_slice(&(RATE * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    // a shorter track is padded with silence, like Node's Buffer.alloc
    for i in 0..len {
        out.extend_from_slice(&pcm.get(i).copied().unwrap_or(0).to_le_bytes());
    }
    let _ = std::fs::write(file, out);
}

/// Writes the two tracks of one chunk and posts it (recorder.js `flush`).
async fn flush(client: &reqwest::Client, port: u16, last: bool) {
    let (body, dir) = {
        let mut g = lock();
        let Some(s) = g.as_mut() else {
            return;
        };
        // how much of this chunk was already heard by the previous one, in seconds (#363);
        // the tails are still there: they are taken just after
        let tail = s.mic_tail.len().max(s.sys_tail.len());
        let overlap = ((tail as f64 / RATE as f64) * 100.0).round() / 100.0;
        // the chunk leaves: the position of the stream moves back with it
        s.stream_pos = s.stream_pos.saturating_sub(s.pull());
        let mic_now = std::mem::take(&mut s.mic_now);
        let sys_now = std::mem::take(&mut s.sys_now);
        let mic = if s.mic_tail.is_empty() {
            mic_now
        } else {
            let mut v = std::mem::take(&mut s.mic_tail);
            v.extend(mic_now);
            v
        };
        let sys = if s.sys_tail.is_empty() {
            sys_now
        } else {
            let mut v = std::mem::take(&mut s.sys_tail);
            v.extend(sys_now);
            v
        };
        s.mic_tail.clear();
        s.sys_tail.clear();
        let len = mic.len().max(sys.len());
        if len == 0 && !last {
            return;
        }
        let now = elapsed(s);
        let n = format!("{:04}", s.index);
        let mic_file = s.dir.join(format!("mic-{n}.wav"));
        let sys_file = s.dir.join(format!("sys-{n}.wav"));
        write_wav(&mic_file, &mic, len);
        write_wav(&sys_file, &sys, len);
        let body = json!({
            "id": s.id,
            "index": s.index,
            "offset": ((s.chunk_start - overlap) * 100.0).round() / 100.0,
            "duration": ((len as f64 / RATE as f64) * 100.0).round() / 100.0,
            "overlap": overlap,
            "micPeak": (rms(&mic) * 10000.0).round() / 10000.0,
            "sysPeak": (rms(&sys) * 10000.0).round() / 10000.0,
            "mic": mic_file.to_string_lossy(),
            "sys": sys_file.to_string_lossy(),
            "last": last,
        });
        s.index += 1;
        s.chunk_start = now;
        if !last {
            if mic.len() > TAIL_SAMPLES {
                s.mic_tail = mic[mic.len() - TAIL_SAMPLES..].to_vec();
            } else {
                s.mic_tail = mic.clone();
            }
            if sys.len() > TAIL_SAMPLES {
                s.sys_tail = sys[sys.len() - TAIL_SAMPLES..].to_vec();
            } else {
                s.sys_tail = sys.clone();
            }
        }
        (body, s.dir.clone())
    };
    let _ = dir;
    post(client, port, "/api/recorder/chunk", body);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streams_each_sample_once() {
        let mut s = Session {
            id: "x".into(),
            dir: PathBuf::new(),
            index: 1,
            chunk_start: 0.0,
            t0: Instant::now(),
            mic: None,
            sys: None,
            live: false,
            mic_now: vec![1, 2, 3],
            sys_now: vec![9],
            stream: true,
            stream_pos: 0,
            stream_at: 0,
            mic_tail: Vec::new(),
            sys_tail: Vec::new(),
            chunk_seconds: 60.0,
            stopping: false,
        };
        let bytes = |v: &[i16]| v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>();
        assert_eq!(s.take_stream(), Some((0, bytes(&[1, 2, 3, 9, 0, 0]))));
        assert_eq!(s.take_stream(), None);
        s.mic_now.push(4);
        assert_eq!(s.take_stream(), Some((3, bytes(&[4, 0]))));
    }
}
