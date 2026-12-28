// A recording made elsewhere (dictaphone, phone memo, past meeting) becomes a note (#647): the file is
// decoded to 16 kHz mono, cut into chunks like the recorder's, and the chunks join the transcription
// queue of transcribe.rs. WAV is read here; other formats go through ffmpeg (or afconvert on macOS)
// when one is installed. The uploaded file is deleted once cut, each chunk once transcribed.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::js::string;
use crate::meetings;

/// Largest file accepted, in bytes.
pub const MAX_BYTES: usize = 500 * 1024 * 1024;
const RATE: u32 = 16_000;
/// Same length and overlap as the desktop recorder's chunks.
const CHUNK_SECONDS: f64 = 60.0;
const OVERLAP_SECONDS: f64 = 1.5;
const CONVERT_TIMEOUT: Duration = Duration::from_secs(15 * 60);

/// A WAV's samples, read on demand as 16 kHz mono (any rate, any channel count).
struct Pcm<'a> {
    data: &'a [u8],
    format: u16,
    channels: usize,
    bytes: usize,
    rate: u32,
    frames: usize,
}

impl Pcm<'_> {
    fn parse(buf: &[u8]) -> Option<Pcm<'_>> {
        if buf.len() < 12 || &buf[0..4] != b"RIFF" || &buf[8..12] != b"WAVE" {
            return None;
        }
        let u16_at = |b: &[u8], i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
        let u32_at = |b: &[u8], i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        let mut fmt: Option<(u16, usize, u32, usize)> = None;
        let mut pos = 12;
        while pos + 8 <= buf.len() {
            let id = &buf[pos..pos + 4];
            let size = u32_at(buf, pos + 4) as usize;
            let body = pos + 8;
            // a streamed WAV may announce a wrong length: take what is there
            let end = body.saturating_add(size).min(buf.len());
            if id == b"fmt " && end - body >= 16 {
                let f = &buf[body..end];
                let mut tag = u16_at(f, 0);
                if tag == 0xFFFE && f.len() >= 26 {
                    tag = u16_at(f, 24);
                }
                fmt = Some((
                    tag,
                    u16_at(f, 2) as usize,
                    u32_at(f, 4),
                    u16_at(f, 14) as usize / 8,
                ));
            } else if id == b"data" {
                let (format, channels, rate, bytes) = fmt?;
                let ok = match format {
                    1 => (1..=4).contains(&bytes),
                    3 => bytes == 4,
                    _ => false,
                };
                if !ok || channels == 0 || rate == 0 {
                    return None;
                }
                let data = &buf[body..end];
                return Some(Pcm {
                    data,
                    format,
                    channels,
                    bytes,
                    rate,
                    frames: data.len() / (channels * bytes),
                });
            }
            pos = body.saturating_add(size).saturating_add(size & 1);
        }
        None
    }

    fn sample(&self, at: usize) -> f32 {
        let b = self.bytes;
        let s = &self.data[at..at + b];
        match (self.format, b) {
            (3, _) => f32::from_le_bytes([s[0], s[1], s[2], s[3]]),
            (_, 1) => (s[0] as f32 - 128.0) / 128.0,
            (_, 2) => i16::from_le_bytes([s[0], s[1]]) as f32 / 32768.0,
            (_, 3) => i32::from_le_bytes([0, s[0], s[1], s[2]]) as f32 / 2_147_483_648.0,
            _ => i32::from_le_bytes([s[0], s[1], s[2], s[3]]) as f32 / 2_147_483_648.0,
        }
    }

    fn frame(&self, i: usize) -> f32 {
        let i = i.min(self.frames.saturating_sub(1));
        let start = i * self.channels * self.bytes;
        let sum: f32 = (0..self.channels)
            .map(|c| self.sample(start + c * self.bytes))
            .sum();
        sum / self.channels as f32
    }

    /// Length once at 16 kHz.
    fn len(&self) -> usize {
        (self.frames as f64 * RATE as f64 / self.rate as f64) as usize
    }

    /// The 16 kHz samples [from, to), resampled by linear interpolation.
    fn range(&self, from: usize, to: usize) -> Vec<i16> {
        let step = self.rate as f64 / RATE as f64;
        (from..to)
            .map(|j| {
                let pos = j as f64 * step;
                let i = pos.floor() as usize;
                let t = (pos - i as f64) as f32;
                let v = if t == 0.0 {
                    self.frame(i)
                } else {
                    self.frame(i) * (1.0 - t) + self.frame(i + 1) * t
                };
                (v.clamp(-1.0, 1.0) * 32767.0).round() as i16
            })
            .collect()
    }
}

/// The whole file as 16 kHz mono samples, or None when it is not a WAV read here.
pub fn decode_wav(buf: &[u8]) -> Option<Vec<i16>> {
    let p = Pcm::parse(buf)?;
    Some(p.range(0, p.len()))
}

/// The chunks of a recording of `len` samples: (start, end, overlap in samples), the recorder's way.
fn spans(len: usize) -> Vec<(usize, usize, usize)> {
    let size = (CHUNK_SECONDS * RATE as f64) as usize;
    let tail = (OVERLAP_SECONDS * RATE as f64) as usize;
    let mut out = Vec::new();
    let mut core = 0;
    while core < len {
        let start = core.saturating_sub(tail);
        let end = (core + size).min(len);
        out.push((start, end, core - start));
        core += size;
    }
    out
}

/// Writes a 16 kHz mono 16-bit WAV, as the recorder does.
pub(crate) fn wav_bytes(pcm: &[i16]) -> Vec<u8> {
    let data_len = (pcm.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + pcm.len() * 2);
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
    for s in pcm {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

fn rms(pcm: &[i16]) -> f64 {
    if pcm.is_empty() {
        return 0.0;
    }
    let sum: f64 = pcm
        .iter()
        .map(|&s| {
            let v = s as f64 / 32768.0;
            v * v
        })
        .sum();
    (sum / pcm.len() as f64).sqrt()
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// A program that turns any audio file into a WAV: ffmpeg if found, else afconvert on macOS.
fn converter() -> Option<(PathBuf, bool)> {
    let exe = if cfg!(windows) {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    };
    // an app opened from the Dock does not get the shell's PATH: look where Homebrew installs too
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    if !cfg!(windows) {
        for d in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"] {
            dirs.push(PathBuf::from(d));
        }
    }
    if let Some(p) = dirs.iter().map(|d| d.join(exe)).find(|p| p.is_file()) {
        return Some((p, true));
    }
    let af = PathBuf::from("/usr/bin/afconvert");
    (cfg!(target_os = "macos") && af.is_file()).then_some((af, false))
}

fn convert(src: &Path, dst: &Path) -> Result<(), String> {
    let Some((exe, ffmpeg)) = converter() else {
        return Err("Ce format demande ffmpeg, qui n'est pas installé sur cet ordinateur. Convertis le fichier en WAV ou installe ffmpeg, puis réessaie.".to_owned());
    };
    let mut c = std::process::Command::new(exe);
    if ffmpeg {
        c.args(["-nostdin", "-hide_banner", "-loglevel", "error", "-y", "-i"])
            .arg(src)
            .args([
                "-vn",
                "-ac",
                "1",
                "-ar",
                "16000",
                "-c:a",
                "pcm_s16le",
                "-f",
                "wav",
            ])
            .arg(dst);
    } else {
        c.args(["-f", "WAVE", "-d", "LEI16@16000", "-c", "1"])
            .arg(src)
            .arg(dst);
    }
    c.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let failed = || "Ce fichier audio n'a pas pu être converti.".to_owned();
    let mut child = c.spawn().map_err(|_| failed())?;
    let t0 = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(st)) if st.success() => return Ok(()),
            Ok(Some(_)) | Err(_) => return Err(failed()),
            Ok(None) if t0.elapsed() > CONVERT_TIMEOUT => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(failed());
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(200)),
        }
    }
}

/// The note's start: the file's last change minus its length (a recorder writes until the end), else now.
fn started_at(modified_ms: &str, seconds: f64) -> String {
    let fmt = |ms: i64| {
        chrono::DateTime::from_timestamp_millis(ms)
            .map(|d| d.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
    };
    modified_ms
        .trim()
        .parse::<i64>()
        .ok()
        .filter(|ms| *ms > 0)
        .and_then(|ms| fmt(ms - (seconds * 1000.0) as i64))
        .unwrap_or_else(meetings::now_iso)
}

fn title_of(name: &str) -> String {
    let base = Path::new(name)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let stem = match base.rsplit_once('.') {
        Some((s, _)) if !s.is_empty() => s.to_owned(),
        _ => base,
    };
    stem.trim().chars().take(200).collect()
}

/// Imports the uploaded `file` (deleted at the end, whatever happens). Answers `{ ok, id, chunks }` or `{ error }`.
pub fn import_file(data_dir: &Path, file: &Path, name: &str, modified_ms: &str) -> Value {
    let converted = file.with_extension("wav.tmp");
    let staging = file.with_extension("audio");
    let r = import_inner(data_dir, file, &converted, &staging, name, modified_ms);
    let _ = std::fs::remove_file(file);
    let _ = std::fs::remove_file(&converted);
    let _ = std::fs::remove_dir_all(&staging);
    r
}

fn import_inner(
    data_dir: &Path,
    file: &Path,
    converted: &Path,
    staging: &Path,
    name: &str,
    modified_ms: &str,
) -> Value {
    let unreadable = || json!({ "error": "Fichier audio vide ou illisible." });
    let no_room = || json!({ "error": "L'audio n'a pas pu être enregistré sur le disque." });
    let Ok(buf) = std::fs::read(file) else {
        return unreadable();
    };
    let buf = if Pcm::parse(&buf).is_some() {
        buf
    } else {
        drop(buf);
        if let Err(e) = convert(file, converted) {
            return json!({ "error": e });
        }
        match std::fs::read(converted) {
            Ok(b) => b,
            Err(_) => return unreadable(),
        }
    };
    let Some(pcm) = Pcm::parse(&buf) else {
        return unreadable();
    };
    let len = pcm.len();
    if len < RATE as usize / 2 {
        return unreadable();
    }
    let seconds = len as f64 / RATE as f64;
    let start = started_at(modified_ms, seconds);
    let end = chrono::DateTime::parse_from_rfc3339(&start)
        .map(|d| {
            (d + chrono::Duration::milliseconds((seconds * 1000.0) as i64))
                .to_utc()
                .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
        })
        .unwrap_or_else(|_| start.clone());
    // the note is made once its audio is ready: seen before, it could be edited, moved or deleted meanwhile
    let _ = std::fs::create_dir_all(staging);
    let mut chunks: Vec<Value> = Vec::new();
    for (k, (from, to, overlap)) in spans(len).into_iter().enumerate() {
        let index = k as i64 + 1;
        let samples = pcm.range(from, to);
        let rel = format!("r1/sys-{index:04}.wav");
        if std::fs::write(
            staging.join(format!("sys-{index:04}.wav")),
            wav_bytes(&samples),
        )
        .is_err()
        {
            return no_room();
        }
        // a single track: it goes in the place of the PC sound, whose voices the engine tells apart
        chunks.push(json!({
            "rec": 1,
            "index": index,
            "offset": round2(from as f64 / RATE as f64),
            "duration": round2((to - from) as f64 / RATE as f64),
            "overlap": round2(overlap as f64 / RATE as f64),
            "micPeak": 0,
            "sysPeak": (rms(&samples) * 10000.0).round() / 10000.0,
            "mic": null,
            "sys": rel,
            "audio": true,
            "transcribed": false,
        }));
    }
    let Some(id) = keep(data_dir, staging, &title_of(name), &start, &end, &chunks) else {
        return no_room();
    };
    // the queue needs the server's runtime; without it, the next start picks the chunks up
    if tokio::runtime::Handle::try_current().is_ok() {
        for c in &chunks {
            crate::transcribe::enqueue(&id, c);
        }
    }
    json!({ "ok": true, "id": id, "chunks": chunks.len(), "duration": round2(seconds) })
}

/// Makes the note, with the audio waiting in `staging`. -> its id, or nothing when the disk refuses it.
fn keep(
    data_dir: &Path,
    staging: &Path,
    title: &str,
    start: &str,
    end: &str,
    chunks: &[Value],
) -> Option<String> {
    let _editing = meetings::editing();
    let mut m = meetings::create(data_dir, &json!({ "title": title }));
    let id = string(m.get("id"));
    let dir = meetings::folder(data_dir).0.join(&id);
    let audio = dir.join("audio");
    m["source"] = json!("import");
    m["createdAt"] = json!(start);
    m["startedAt"] = json!(start);
    m["endedAt"] = json!(end);
    m["status"] = json!("enregistrée");
    m["transcriptFinal"] = json!(false);
    m["recordings"] = json!([{ "rec": 1, "startedAt": start, "endedAt": end, "imported": true }]);
    m["chunks"] = json!(chunks);
    let kept = std::fs::create_dir_all(&audio)
        .and_then(|_| meetings::move_note(staging, &audio.join("r1")))
        .and_then(|_| meetings::write_note(data_dir, &m));
    if kept.is_err() {
        let _ = std::fs::remove_dir_all(&dir);
        return None;
    }
    Some(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A WAV of `seconds` of a 440 Hz tone, built here (no binary file in the repository).
    fn tone(rate: u32, channels: u16, bits: u16, seconds: f64) -> Vec<u8> {
        let frames = (rate as f64 * seconds) as usize;
        let mut data = Vec::new();
        for i in 0..frames {
            let v = (i as f64 * 440.0 * std::f64::consts::TAU / rate as f64).sin() * 0.5;
            for _ in 0..channels {
                match bits {
                    16 => data.extend_from_slice(&((v * 32767.0) as i16).to_le_bytes()),
                    _ => data.extend_from_slice(&(v as f32).to_le_bytes()),
                }
            }
        }
        let format: u16 = if bits == 32 { 3 } else { 1 };
        let block = channels * bits / 8;
        let mut out = Vec::new();
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        out.extend_from_slice(b"WAVEfmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&format.to_le_bytes());
        out.extend_from_slice(&channels.to_le_bytes());
        out.extend_from_slice(&rate.to_le_bytes());
        out.extend_from_slice(&(rate * block as u32).to_le_bytes());
        out.extend_from_slice(&block.to_le_bytes());
        out.extend_from_slice(&bits.to_le_bytes());
        // an extra chunk before the data, as many recorders write
        out.extend_from_slice(b"LIST");
        out.extend_from_slice(&3u32.to_le_bytes());
        out.extend_from_slice(b"abc\0");
        out.extend_from_slice(b"data");
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&data);
        out
    }

    #[test]
    fn decodes_wav_to_16k_mono() {
        let same = decode_wav(&tone(16_000, 1, 16, 2.0)).unwrap();
        assert_eq!(same.len(), 32_000);
        let stereo = decode_wav(&tone(44_100, 2, 16, 2.0)).unwrap();
        assert_eq!(stereo.len(), 32_000);
        assert!(rms(&stereo) > 0.3 && rms(&stereo) < 0.4);
        let float = decode_wav(&tone(48_000, 1, 32, 1.0)).unwrap();
        assert_eq!(float.len(), 16_000);
        assert!(decode_wav(b"ID3 not a wav at all").is_none());
    }

    #[test]
    fn cuts_like_the_recorder() {
        let s = spans(150 * 16_000);
        assert_eq!(s.len(), 3);
        assert_eq!(s[0], (0, 960_000, 0));
        assert_eq!(s[1], (960_000 - 24_000, 1_920_000, 24_000));
        assert_eq!(s[2], (1_920_000 - 24_000, 2_400_000, 24_000));
        assert!(spans(0).is_empty());
    }

    #[test]
    fn imports_a_wav_as_a_note_with_its_chunks() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path();
        let upload = data.join("upload.part");
        std::fs::write(&upload, tone(22_050, 2, 16, 125.0)).unwrap();
        // 2026-01-01T10:02:05Z, the end of a 125 s recording
        let r = import_file(data, &upload, "Mémo vocal 12.wav", "1767261725000");
        assert_eq!(r["ok"], true, "{r}");
        assert_eq!(r["chunks"], 3);
        assert!(!upload.exists(), "the uploaded file is deleted once cut");
        assert!(!upload.with_extension("audio").exists());
        let id = string(r.get("id"));
        let m = meetings::read(data, &id).unwrap();
        assert_eq!(m["title"], "Mémo vocal 12");
        assert_eq!(m["source"], "import");
        assert_eq!(m["status"], "enregistrée");
        assert_eq!(m["startedAt"], "2026-01-01T10:00:00.000Z");
        assert_eq!(m["createdAt"], "2026-01-01T10:00:00.000Z");
        assert_eq!(m["endedAt"], "2026-01-01T10:02:05.000Z");
        let chunks = m["chunks"].as_array().unwrap();
        assert_eq!(chunks[1]["offset"], 58.5);
        assert_eq!(chunks[1]["overlap"], 1.5);
        assert_eq!(chunks[2]["duration"], 6.5);
        assert!(chunks
            .iter()
            .all(|c| c["mic"].is_null() && c["sysPeak"].as_f64().unwrap() > 0.1));
        let audio = meetings::folder(data).0.join(&id).join("audio");
        let first = std::fs::read(audio.join("r1/sys-0001.wav")).unwrap();
        assert_eq!(crate::stt::wav_seconds(&first), 60.0);
        // the chunks wait in the queue: the transcription picks up every one that has audio and no text
        assert_eq!(crate::transcribe::pending_count(data, &id), 3);
    }

    #[test]
    fn refuses_an_empty_file_without_creating_a_note() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path();
        let upload = data.join("upload.part");
        std::fs::write(&upload, tone(16_000, 1, 16, 0.1)).unwrap();
        let r = import_file(data, &upload, "vide.wav", "");
        assert!(r.get("error").is_some());
        assert_eq!(meetings::list(data), json!([]));
        assert!(!upload.exists());
    }

    #[test]
    fn titles_and_dates() {
        assert_eq!(title_of("dossier/Appel client.m4a"), "Appel client");
        assert_eq!(title_of(".wav"), ".wav");
        assert!(!started_at("pas une date", 10.0).is_empty());
    }
}
