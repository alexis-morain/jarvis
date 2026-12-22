// Capturing the microphone and the computer's sound, the way recorder.js and Launcher.cs do it:
// 16 kHz mono 16-bit PCM, one track per source. On Linux and macOS the command-line recorders are
// used (the same ones recorder.js runs); on Windows WASAPI captures the microphone and the loopback
// of the output. The samples stay in memory: they are written to WAV files by recorder.rs only.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

pub const RATE: u32 = 16000;

pub struct Capture {
    rx: Receiver<Vec<i16>>,
    level: Arc<AtomicU32>,
    error: Arc<Mutex<String>>,
    stop: Arc<AtomicBool>,
}

impl Capture {
    /// Everything captured since the last call.
    pub fn take(&self) -> Vec<i16> {
        let mut out = Vec::new();
        while let Ok(mut b) = self.rx.try_recv() {
            out.append(&mut b);
        }
        out
    }

    pub fn level(&self) -> f64 {
        f32::from_bits(self.level.load(Ordering::Relaxed)) as f64
    }

    pub fn error(&self) -> String {
        self.error.lock().map(|e| e.clone()).unwrap_or_default()
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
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

/// Records a chunk's level so the sphere follows the voice (recorder.js `Track.level`).
fn update_level(level: &Arc<AtomicU32>, samples: &[i16]) {
    let now = rms(samples) as f32;
    let prev = f32::from_bits(level.load(Ordering::Relaxed));
    level.store((now.max(prev * 0.85)).to_bits(), Ordering::Relaxed);
}

/// The command-line recorder for one track, on Linux and macOS (recorder.js `commandFor`).
#[cfg(not(windows))]
fn command_for(track: &str) -> Option<(String, Vec<String>)> {
    use std::path::PathBuf;
    let which = |cmd: &str| -> Option<String> {
        let path = std::env::var("PATH").unwrap_or_default();
        for dir in
            path.split(':')
                .chain(["/usr/bin", "/bin", "/usr/local/bin", "/opt/homebrew/bin"])
        {
            if dir.is_empty() {
                continue;
            }
            let f = PathBuf::from(dir).join(cmd);
            if f.is_file() {
                return Some(f.to_string_lossy().to_string());
            }
        }
        None
    };
    if cfg!(target_os = "linux") {
        if let Some(parec) = which("parec") {
            let device = if track == "mic" {
                "@DEFAULT_SOURCE@"
            } else {
                "@DEFAULT_MONITOR@"
            };
            return Some((
                parec,
                vec![
                    "--raw".into(),
                    "--format=s16le".into(),
                    format!("--rate={RATE}"),
                    "--channels=1".into(),
                    "--latency-msec=200".into(),
                    "--client-name=Jarvis".into(),
                    format!("--device={device}"),
                ],
            ));
        }
        if let Some(pw) = which("pw-record") {
            let mut args = vec![
                "--raw".into(),
                format!("--rate={RATE}"),
                "--channels=1".into(),
                "--format=s16".into(),
            ];
            if track == "sys" {
                args.push("-P".into());
                args.push("{ stream.capture.sink=true }".into());
            }
            args.push("-".into());
            return Some((pw, args));
        }
        if track == "mic" {
            if let Some(arecord) = which("arecord") {
                return Some((
                    arecord,
                    vec![
                        "-q".into(),
                        "-t".into(),
                        "raw".into(),
                        "-f".into(),
                        "S16_LE".into(),
                        "-r".into(),
                        RATE.to_string(),
                        "-c".into(),
                        "1".into(),
                    ],
                ));
            }
        }
        return None;
    }
    // macOS: the helper built by the installer (ScreenCaptureKit for the system sound).
    let helper = mac_helper()?;
    Some((
        helper,
        vec![if track == "mic" { "mic" } else { "system" }.to_owned()],
    ))
}

/// jarvis-audio, beside the program in Jarvis.app.
#[cfg(not(windows))]
pub fn mac_helper() -> Option<String> {
    let candidates = [
        std::env::var("JARVIS_AUDIO_HELPER").unwrap_or_default(),
        std::env::current_exe()
            .ok()?
            .parent()?
            .join("jarvis-audio")
            .to_string_lossy()
            .to_string(),
    ];
    candidates
        .into_iter()
        .find(|c| !c.is_empty() && std::path::Path::new(c).is_file())
}

/// What the recorder said when it stopped by itself: jarvis-audio writes "<code>: <details>".
#[cfg(not(windows))]
fn error_message(track: &str, said: &str) -> &'static str {
    let code = |c: &str| said.lines().any(|l| l.split(':').next() == Some(c));
    if code("permission-microphone") {
        "Jarvis n'a pas le droit d'utiliser le micro. Ouvre Réglages Système > Confidentialité et sécurité > Micro, active Jarvis, puis relance l'enregistrement."
    } else if code("permission-screen") {
        "Pour entendre les autres, autorise Jarvis dans Réglages Système > Confidentialité et sécurité > Enregistrement de l'écran, puis relance l'enregistrement. En attendant, seul ton micro est enregistré."
    } else if code("unsupported-system") {
        "Le son de l'ordinateur ne s'enregistre qu'à partir de macOS 13. Seul ton micro est enregistré."
    } else if code("no-microphone") {
        "Aucun micro trouvé. Branche un micro, puis relance l'enregistrement."
    } else if track == "mic" {
        "Jarvis n'arrive pas à utiliser le micro."
    } else if cfg!(target_os = "linux") {
        "Jarvis n'arrive pas à capter le son de l'ordinateur. Seul ton micro est enregistré."
    } else {
        "Jarvis n'arrive pas à capter le son de l'ordinateur."
    }
}

/// Captures one track. `None` when this computer has no recorder for it.
pub fn start(track: &str) -> Option<Capture> {
    let (tx, rx) = channel::<Vec<i16>>();
    let level = Arc::new(AtomicU32::new(0));
    let error = Arc::new(Mutex::new(String::new()));
    let stop = Arc::new(AtomicBool::new(false));
    let ok = {
        #[cfg(windows)]
        {
            start_windows(track, tx, level.clone(), error.clone(), stop.clone())
        }
        #[cfg(not(windows))]
        {
            start_command(track, tx, level.clone(), error.clone(), stop.clone())
        }
    };
    if !ok {
        return None;
    }
    Some(Capture {
        rx,
        level,
        error,
        stop,
    })
}

#[cfg(not(windows))]
fn start_command(
    track: &str,
    tx: Sender<Vec<i16>>,
    level: Arc<AtomicU32>,
    error: Arc<Mutex<String>>,
    stop: Arc<AtomicBool>,
) -> bool {
    let Some((cmd, args)) = command_for(track) else {
        return false;
    };
    let track = track.to_owned();
    std::thread::spawn(move || {
        use std::io::Read;
        let fail = |said: &str| {
            if let Ok(mut g) = error.lock() {
                *g = error_message(&track, said).to_owned();
            }
        };
        let mut child = match std::process::Command::new(&cmd)
            .args(&args)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .stdin(std::process::Stdio::null())
            .spawn()
        {
            Ok(c) => c,
            Err(_) => return fail(""),
        };
        let mut stdout = match child.stdout.take() {
            Some(s) => s,
            None => return,
        };
        let mut buf = vec![0u8; 8192];
        let mut odd: Option<u8> = None;
        loop {
            if stop.load(Ordering::Relaxed) {
                let _ = child.kill();
                break;
            }
            match stdout.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    let mut bytes = buf[..n].to_vec();
                    if let Some(b) = odd.take() {
                        bytes.insert(0, b);
                    }
                    if bytes.len() % 2 == 1 {
                        odd = bytes.pop();
                    }
                    let samples: Vec<i16> = bytes
                        .chunks_exact(2)
                        .map(|c| i16::from_le_bytes([c[0], c[1]]))
                        .collect();
                    if samples.is_empty() {
                        continue;
                    }
                    update_level(&level, &samples);
                    if tx.send(samples).is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
        if !stop.load(Ordering::Relaxed) {
            level.store(0, Ordering::Relaxed);
            let mut said = String::new();
            if let Some(mut e) = child.stderr.take() {
                let _ = e.read_to_string(&mut said);
            }
            fail(&said);
        }
        let _ = child.wait();
    });
    true
}

#[cfg(windows)]
fn start_windows(
    track: &str,
    tx: Sender<Vec<i16>>,
    level: Arc<AtomicU32>,
    error: Arc<Mutex<String>>,
    stop: Arc<AtomicBool>,
) -> bool {
    use std::collections::VecDeque;
    use wasapi::{initialize_mta, Direction, SampleType, StreamMode, WaveFormat};

    let track = track.to_owned();
    std::thread::spawn(move || {
        let _ = initialize_mta();
        let direction = if track == "sys" {
            Direction::Render
        } else {
            Direction::Capture
        };
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            let device = wasapi::get_default_device(&direction)?;
            let mut audio_client = device.get_iaudioclient()?;
            let format = WaveFormat::new(16, 16, &SampleType::Int, RATE as usize, 1, None);
            let blockalign = format.get_blockalign() as usize;
            let (_, min_time) = audio_client.get_device_period()?;
            let mode = StreamMode::EventsShared {
                autoconvert: true,
                buffer_duration_hns: min_time,
            };
            // a render device read with Capture is the loopback of what the computer plays
            audio_client.initialize_client(&format, &Direction::Capture, &mode)?;
            let h_event = audio_client.set_get_eventhandle()?;
            let capture = audio_client.get_audiocaptureclient()?;
            audio_client.start_stream()?;
            let mut queue: VecDeque<u8> = VecDeque::new();
            let mut samples: Vec<i16> = Vec::new();
            while !stop.load(Ordering::Relaxed) {
                capture.read_from_device_to_deque(&mut queue)?;
                samples.clear();
                while queue.len() >= 2 {
                    let lo = queue.pop_front().unwrap_or(0);
                    let hi = queue.pop_front().unwrap_or(0);
                    samples.push(i16::from_le_bytes([lo, hi]));
                }
                if !samples.is_empty() {
                    update_level(&level, &samples);
                    if tx.send(samples.clone()).is_err() {
                        break;
                    }
                }
                if h_event.wait_for_event(1000).is_err() {
                    break;
                }
            }
            audio_client.stop_stream()?;
            let _ = blockalign;
            Ok(())
        })();
        if let Err(e) = result {
            if let Ok(mut g) = error.lock() {
                *g = e.to_string();
            }
        }
    });
    true
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;

    #[test]
    fn a_refused_permission_says_where_to_allow_it() {
        assert!(error_message("mic", "permission-microphone\n").contains("> Micro"));
        assert!(error_message("sys", "permission-screen: declined\n").contains("de l'écran"));
        assert!(error_message("mic", "Connection refused").contains("utiliser le micro"));
    }
}
