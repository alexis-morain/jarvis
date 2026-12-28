// The transcription on this computer (stt.js `local`): whisper.cpp's whisper-server, downloaded on first use
// and run on 127.0.0.1 only. Its folder is whisper/ in the data folder: one for the program, one for the models.
// A model another app already put on this computer is used where it is: never copied, changed or deleted.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::process::{Child, Command};

use crate::js::string;

// v1.9.2 is the latest official release that ships Windows and Linux builds; to update, change the version
// and every sum. None is published for macOS: Homebrew's whisper-cpp is used there.
const VERSION: &str = "v1.9.2";
const BUILDS: [(&str, &str, &str); 3] = [
    (
        "windows-x86_64",
        "whisper-bin-x64.zip",
        "49dcc16de826f20bd53d44f947a1ae49dfa81f86cad67a64d80820cb192d674a",
    ),
    (
        "linux-x86_64",
        "whisper-bin-ubuntu-x64.tar.gz",
        "46811a3ecf584307480a220b9ef5ff81b7b22dc41577cbc274ce3afc61f753b1",
    ),
    (
        "linux-aarch64",
        "whisper-bin-ubuntu-arm64.tar.gz",
        "7e26fa6a36d9174d5c0bf033ccbc026c3b5e569e2ee787058241346ef5392719",
    ),
];
/// Multilingual models, pinned to one commit of the whisper.cpp model repository.
const MODELS_URL: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/";

struct Model {
    id: &'static str,
    name: &'static str,
    file: &'static str,
    size_mb: u64,
    min_ram_gb: u64,
    sha256: &'static str,
}

const MODELS: [Model; 3] = [
    Model {
        id: "base",
        name: "Rapide",
        file: "ggml-base-q8_0.bin",
        size_mb: 82,
        min_ram_gb: 0,
        sha256: "c577b9a86e7e048a0b7eada054f4dd79a56bbfa911fbdacf900ac5b567cbb7d9",
    },
    Model {
        id: "small",
        name: "Équilibré",
        file: "ggml-small-q8_0.bin",
        size_mb: 265,
        min_ram_gb: 8,
        sha256: "49c8fb02b65e6049d5fa6c04f81f53b867b5ec9540406812c643f177317f779f",
    },
    Model {
        id: "large-v3-turbo",
        name: "Précis",
        file: "ggml-large-v3-turbo-q5_0.bin",
        size_mb: 574,
        min_ram_gb: 16,
        sha256: "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2",
    },
];
const IDLE_STOP: Duration = Duration::from_secs(10 * 60);

struct Running {
    child: Child,
    port: u16,
    model: &'static str,
    used: Instant,
}

static RUNNING: Mutex<Option<Running>> = Mutex::new(None);
/// The download in progress (null when none), and why the last one failed.
static PROGRESS: Mutex<Value> = Mutex::new(Value::Null);
static ERROR: Mutex<&'static str> = Mutex::new("");

fn text_of(code: &str) -> &'static str {
    match code {
        "installNetwork" => "Installation impossible : vérifie ta connexion Internet, puis réessaie.",
        "installCorrupt" => "Installation impossible : le fichier téléchargé est abîmé. Réessaie.",
        "installMac" => "Sur Mac, installe d'abord le programme whisper-cpp avec Homebrew (commande : brew install whisper-cpp), puis réessaie.",
        "installUnsupported" => "La transcription sur ce PC n'est pas disponible pour ce type d'ordinateur.",
        _ => "Installation impossible. Réessaie, ou choisis un autre moteur de transcription.",
    }
}

fn build() -> Option<(&'static str, &'static str)> {
    let here = format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH);
    BUILDS
        .iter()
        .find(|(k, _, _)| *k == here)
        .map(|(_, file, sum)| (*file, *sum))
}

fn root(data_dir: &Path) -> PathBuf {
    data_dir.join("whisper")
}

fn model_path(data_dir: &Path, m: &Model) -> PathBuf {
    root(data_dir).join("models").join(m.file)
}

/// Where other apps keep whisper.cpp models: OpenWhispr, then the shared cache of the command line tools.
fn shared_dirs() -> Vec<PathBuf> {
    // the tests must not depend on what the computer running them holds
    if cfg!(test) {
        return Vec::new();
    }
    let Some(home) = crate::local_files::home_dir() else {
        return Vec::new();
    };
    ["openwhispr/whisper-models", "whisper"]
        .iter()
        .map(|d| home.join(".cache").join(d))
        .collect()
}

/// A file whisper.cpp can load starts with "ggml", written as a little-endian number.
fn is_ggml(path: &Path) -> bool {
    let mut magic = [0; 4];
    std::fs::File::open(path).is_ok_and(|mut f| f.read_exact(&mut magic).is_ok())
        && magic == *b"lmgg"
}

/// The same model in one of `dirs`, whatever its precision: the full one or a lighter version of it.
fn find_shared(dirs: &[PathBuf], m: &Model) -> Option<PathBuf> {
    dirs.iter()
        .flat_map(|d| {
            ["", "-q8_0", "-q5_1", "-q5_0"].map(|q| d.join(format!("ggml-{}{q}.bin", m.id)))
        })
        .find(|p| is_ggml(p))
}

/// The file of a model on this computer: Nemos's own first, else the one of another app.
fn model_file(data_dir: &Path, m: &Model) -> Option<PathBuf> {
    let own = model_path(data_dir, m);
    if own.exists() {
        return Some(own);
    }
    find_shared(&shared_dirs(), m)
}

fn file_mb(path: &Path) -> Option<u64> {
    std::fs::metadata(path).ok().map(|f| f.len() / 1_000_000)
}

fn find_in(dir: &Path, name: &str) -> Option<PathBuf> {
    let entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .collect();
    entries
        .iter()
        .find(|p| p.is_file() && p.file_name().is_some_and(|n| n == name))
        .cloned()
        .or_else(|| {
            entries
                .iter()
                .filter(|p| p.is_dir())
                .find_map(|p| find_in(p, name))
        })
}

fn server(data_dir: &Path) -> Option<PathBuf> {
    let name = format!("whisper-server{}", std::env::consts::EXE_SUFFIX);
    find_in(&root(data_dir).join(VERSION), &name).or_else(|| {
        let homebrew = ["/opt/homebrew/bin", "/usr/local/bin"];
        homebrew
            .iter()
            .filter(|_| cfg!(target_os = "macos"))
            .map(|d| Path::new(d).join(&name))
            .find(|p| p.exists())
    })
}

/// The model chosen in the settings, or the best of those installed.
fn chosen(data_dir: &Path) -> Option<(&'static Model, PathBuf)> {
    let mut here: Vec<(&Model, PathBuf)> = MODELS
        .iter()
        .filter_map(|m| Some((m, model_file(data_dir, m)?)))
        .collect();
    let want = string(crate::settings::read_settings(data_dir).get("localModel"));
    match here.iter().position(|(m, _)| m.id == want) {
        Some(i) => Some(here.swap_remove(i)),
        None => here.pop(),
    }
}

fn recommended() -> &'static str {
    let ram = crate::machine::total_memory_gb();
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    match ram {
        r if r >= 16.0 && cores >= 8 => "large-v3-turbo",
        r if r >= 8.0 => "small",
        _ => "base",
    }
}

pub fn installed(data_dir: &Path) -> bool {
    chosen(data_dir).is_some() && server(data_dir).is_some()
}

/// The process running the engine, 0 when it is stopped.
pub fn pid() -> u64 {
    let r = RUNNING.lock().unwrap();
    r.as_ref().and_then(|r| r.child.id()).unwrap_or(0).into()
}

pub fn status(data_dir: &Path) -> Value {
    let m = chosen(data_dir);
    json!({
        "installed": m.is_some() && server(data_dir).is_some(),
        "running": pid() != 0,
        "model": m.as_ref().map_or("", |(m, _)| m.id),
        "sizeMb": m.as_ref().map_or(0, |(m, file)| file_mb(file).unwrap_or(m.size_mb)),
        "progress": *PROGRESS.lock().unwrap(),
        "error": *ERROR.lock().unwrap(),
        "supported": build().is_some() || cfg!(target_os = "macos"),
        "recommended": recommended(),
        "models": MODELS.iter().map(|m| {
            let own = model_path(data_dir, m).exists();
            let file = model_file(data_dir, m);
            // the file of another app may be a heavier version of the same model
            let shared = file.as_deref().filter(|_| !own);
            json!({
                "id": m.id, "name": m.name, "minRamGb": m.min_ram_gb,
                "sizeMb": shared.and_then(file_mb).unwrap_or(m.size_mb),
                "installed": file.is_some(),
                "shared": shared.is_some(),
            })
        }).collect::<Vec<_>>(),
    })
}

/// Downloads `url` to `dest`, which only exists once complete and, when a sum is given, checked.
pub(crate) async fn download(
    url: &str,
    dest: &Path,
    sha256: Option<&str>,
    mut on_bytes: impl FnMut(u64, u64),
) -> Result<(), &'static str> {
    let net = |_| "installNetwork";
    let mut res = reqwest::Client::new()
        .get(url)
        .timeout(Duration::from_secs(3 * 3600))
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(net)?;
    let total = res.content_length().unwrap_or(0);
    let part = PathBuf::from(format!("{}.part", dest.display()));
    let disk = |_: std::io::Error| "installFailed";
    if let Some(dir) = dest.parent() {
        std::fs::create_dir_all(dir).map_err(disk)?;
    }
    let mut hash = Sha256::new();
    let mut got = 0;
    let done = async {
        let mut out = std::fs::File::create(&part).map_err(disk)?;
        while let Some(chunk) = res.chunk().await.map_err(net)? {
            hash.update(&chunk);
            out.write_all(&chunk).map_err(disk)?;
            got += chunk.len() as u64;
            on_bytes(got, total);
        }
        if total > 0 && got != total {
            return Err("installNetwork");
        }
        Ok(())
    }
    .await;
    let sum: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    let done = done.and_then(|()| match sha256 {
        Some(wanted) if wanted != sum => Err("installCorrupt"),
        _ => std::fs::rename(&part, dest).map_err(disk),
    });
    if done.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    done
}

/// A program without a console window.
pub(crate) fn quiet(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut c = Command::new(program);
    #[cfg(windows)]
    c.creation_flags(0x0800_0000);
    c.stdin(Stdio::null());
    c
}

fn report(step: &str, model: &str, got: u64, total: u64) {
    let percent = (total > 0).then(|| (got as f64 / total as f64 * 100.0).round() as u64);
    *PROGRESS.lock().unwrap() = json!({
        "step": step, "model": model, "received": got, "total": total, "percent": percent,
    });
}

async fn install_program(data_dir: &Path, model: &str) -> Result<(), &'static str> {
    if server(data_dir).is_some() {
        return Ok(());
    }
    let Some((file, sum)) = build() else {
        return Err(if cfg!(target_os = "macos") {
            "installMac"
        } else {
            "installUnsupported"
        });
    };
    let archive = root(data_dir).join(file);
    let url = format!("https://github.com/ggml-org/whisper.cpp/releases/download/{VERSION}/{file}");
    download(&url, &archive, Some(sum), |got, total| {
        report("program", model, got, total)
    })
    .await?;
    let dir = root(data_dir).join(VERSION);
    std::fs::create_dir_all(&dir).map_err(|_| "installFailed")?;
    // Windows's own tar reads .zip files; the one of Git, which may come first in the PATH, does not
    let tar = match std::env::var("SystemRoot") {
        Ok(w) if cfg!(windows) => format!("{w}\\System32\\tar.exe"),
        _ => "tar".to_owned(),
    };
    let out = quiet(tar)
        .arg("-xf")
        .arg(&archive)
        .arg("-C")
        .arg(&dir)
        .status()
        .await;
    let _ = std::fs::remove_file(&archive);
    if !out.is_ok_and(|s| s.success()) || server(data_dir).is_none() {
        return Err("installFailed");
    }
    Ok(())
}

/// Starts the installation in the background; `status` tells how it goes. "" picks the model for this computer.
pub fn install(data_dir: &Path, model: &str) -> Value {
    let id = if model.is_empty() {
        recommended()
    } else {
        model
    };
    let Some(m) = MODELS.iter().find(|m| m.id == id) else {
        return json!({ "error": "Modèle inconnu.", "code": "unknownModel" });
    };
    {
        let mut p = PROGRESS.lock().unwrap();
        if !p.is_null() {
            return json!({ "ok": true });
        }
        *p =
            json!({ "step": "program", "model": m.id, "received": 0, "total": 0, "percent": null });
    }
    *ERROR.lock().unwrap() = "";
    let data_dir = data_dir.to_path_buf();
    tokio::spawn(async move {
        let done = async {
            install_program(&data_dir, m.id).await?;
            if model_file(&data_dir, m).is_none() {
                let dest = model_path(&data_dir, m);
                let url = format!("{MODELS_URL}{}", m.file);
                download(&url, &dest, Some(m.sha256), |got, total| {
                    report("model", m.id, got, total)
                })
                .await?;
            }
            Ok(())
        }
        .await;
        match done {
            Ok(()) => {
                crate::settings::save_settings(&data_dir, &json!({ "localModel": m.id }));
                stop();
            }
            Err(code) => {
                let line = format!("Transcription sur ce PC : installation échouée ({code})");
                crate::wake_log::wake_log(&data_dir, &line);
                *ERROR.lock().unwrap() = text_of(code);
            }
        }
        *PROGRESS.lock().unwrap() = Value::Null;
    });
    json!({ "ok": true })
}

/// Takes a model off this computer (#516): the engine stops first, so the file is free on Windows.
pub async fn remove_model(data_dir: &Path, id: &str) -> Value {
    let Some(m) = MODELS.iter().find(|m| m.id == id) else {
        return json!({ "error": "Modèle inconnu." });
    };
    if !PROGRESS.lock().unwrap().is_null() {
        return json!({ "error": "Un téléchargement est en cours : attends qu'il se termine." });
    }
    let running = RUNNING.lock().unwrap().take();
    if let Some(mut r) = running {
        let _ = tokio::time::timeout(Duration::from_secs(3), r.child.kill()).await;
    }
    match std::fs::remove_file(model_path(data_dir, m)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            json!({ "error": "Impossible de supprimer ce modèle. Réessaie dans un instant." })
        }
        _ => json!({ "ok": true }),
    }
}

/// Also called when Nemos quits.
pub fn stop() {
    if let Some(mut r) = RUNNING.lock().unwrap().take() {
        let _ = r.child.start_kill();
    }
}

fn base_url(port: u16) -> String {
    format!("http://127.0.0.1:{port}/v1")
}

fn already(data_dir: &Path) -> Option<String> {
    let mut g = RUNNING.lock().unwrap();
    let r = g.as_mut()?;
    let same = chosen(data_dir).is_some_and(|(m, _)| m.id == r.model);
    if !same || !matches!(r.child.try_wait(), Ok(None)) {
        let _ = r.child.start_kill();
        *g = None;
        return None;
    }
    r.used = Instant::now();
    Some(base_url(r.port))
}

/// The address of the engine, started when needed. Err: "localMissing" or "localStart".
pub async fn ensure_running(data_dir: &Path) -> Result<String, &'static str> {
    static STARTING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _one = STARTING.lock().await;
    if let Some(url) = already(data_dir) {
        return Ok(url);
    }
    let (Some((m, file)), Some(exe)) = (chosen(data_dir), server(data_dir)) else {
        return Err("localMissing");
    };
    let port = std::net::TcpListener::bind(("127.0.0.1", 0))
        .and_then(|l| l.local_addr())
        .map_err(|_| "localStart")?
        .port();
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let mut child = quiet(&exe)
        .arg("-m")
        .arg(file)
        .args(["--host", "127.0.0.1", "--port", &port.to_string()])
        .args(["--inference-path", "/v1/audio/transcriptions"])
        .args(["-t", &threads.saturating_sub(1).clamp(1, 8).to_string()])
        .current_dir(exe.parent().unwrap_or(data_dir))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|_| "localStart")?;
    let client = reqwest::Client::new();
    let until = Instant::now() + Duration::from_secs(120);
    while Instant::now() < until && matches!(child.try_wait(), Ok(None)) {
        let health = client
            .get(format!("http://127.0.0.1:{port}/health"))
            .timeout(Duration::from_secs(2))
            .send()
            .await;
        if health.is_ok_and(|r| r.status().is_success()) {
            *RUNNING.lock().unwrap() = Some(Running {
                child,
                port,
                model: m.id,
                used: Instant::now(),
            });
            tokio::spawn(stop_when_idle(port));
            return Ok(base_url(port));
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    crate::wake_log::wake_log(
        data_dir,
        "Transcription sur ce PC : le moteur n'a pas démarré",
    );
    Err("localStart")
}

async fn stop_when_idle(port: u16) {
    loop {
        tokio::time::sleep(Duration::from_secs(60)).await;
        let idle = match &*RUNNING.lock().unwrap() {
            Some(r) if r.port == port => r.used.elapsed() > IDLE_STOP,
            _ => return,
        };
        if idle {
            return stop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_installed_once_the_program_and_a_model_are_there() {
        let d = std::env::temp_dir().join(format!("nemos-whisper-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let bin = root(&d).join(VERSION).join("Release");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(root(&d).join("models")).unwrap();
        std::fs::write(model_path(&d, &MODELS[0]), "x").unwrap();
        if !cfg!(target_os = "macos") {
            assert!(!installed(&d));
        }
        let name = format!("whisper-server{}", std::env::consts::EXE_SUFFIX);
        std::fs::write(bin.join(name), "x").unwrap();
        assert!(installed(&d));
        assert_eq!(status(&d)["model"], "base");
        std::fs::write(model_path(&d, &MODELS[1]), "x").unwrap();
        assert_eq!(status(&d)["model"], "small");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn finds_the_models_of_other_apps() {
        let d = std::env::temp_dir().join(format!("nemos-shared-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let dirs = [d.join("first"), d.join("second")];
        for x in &dirs {
            std::fs::create_dir_all(x).unwrap();
        }
        let [base, small, turbo] = &MODELS;
        assert_eq!(find_shared(&dirs, turbo), None);
        // the full model, not only the lighter version Nemos downloads
        let full = dirs[1].join("ggml-large-v3-turbo.bin");
        std::fs::write(&full, b"lmgg and the rest").unwrap();
        assert_eq!(find_shared(&dirs, turbo), Some(full));
        let light = dirs[0].join("ggml-large-v3-turbo-q5_0.bin");
        std::fs::write(&light, b"lmgg").unwrap();
        assert_eq!(find_shared(&dirs, turbo), Some(light));
        // English only, or not a model: left alone
        std::fs::write(dirs[0].join("ggml-small.en.bin"), b"lmgg").unwrap();
        std::fs::write(dirs[0].join("ggml-small.bin"), b"<html>").unwrap();
        std::fs::write(dirs[0].join("ggml-base.bin"), b"").unwrap();
        assert_eq!(find_shared(&dirs, small), None);
        assert_eq!(find_shared(&dirs, base), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// `cargo test -- --ignored` with NEMOS_DATA on a data folder where the engine is installed.
    #[tokio::test]
    #[ignore]
    async fn transcribes_with_the_real_engine() {
        let d = PathBuf::from(std::env::var("NEMOS_DATA").unwrap());
        let url = ensure_running(&d).await.unwrap();
        assert_eq!(ensure_running(&d).await.unwrap(), url);
        assert_ne!(pid(), 0);
        stop();
    }
}
