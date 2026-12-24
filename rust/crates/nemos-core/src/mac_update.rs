// One-click update of the macOS app (#651): download the release's .dmg and its minisign signature,
// verify, then replace the .app bundle, keeping the old one until the new one is in place.
// Nothing here is cfg(macos): the pure parts are tested on the three systems.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::OnceLock;
use std::time::Duration;

use minisign_verify::{PublicKey, Signature};
use serde_json::Value;

use crate::updater;

/// The project's update key (the .pub file of `tauri signer`, in base64). The release signs with
/// its private half (.github/scripts/publish-release.sh).
const PUBLIC_KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IEVFQTFGNTlFNkY4NDM0N0YKUldSL05JUnZudldoN3FrVlRsdHlwN0tUWEhCRlFYTkp6UFJJdDJGVXRvWHA4b1FjcDFtcTU0Qi8K";
/// `identifier` of tauri.conf.json.
const IDENTIFIER: &str = "com.nemos-suite.desktop";
/// `productName` of tauri.conf.json: the app inside the disk image.
const APP_IN_DMG: &str = "Nemos Desktop.app";
const MAX_DMG: usize = 500 * 1024 * 1024;

const TEMPORARY: &str = "Nemos est lancé depuis l'image disque ou une copie temporaire : glisse Nemos Desktop dans Applications, puis rouvre-le.";
const READ_ONLY: &str =
    "Nemos ne peut pas remplacer l'application dans son dossier (droits insuffisants).";
const UNSIGNED: &str =
    "Cette version n'a pas de signature : installe-la depuis la page de téléchargement.";
const BAD_SIGNATURE: &str = "La signature de la mise à jour est invalide : rien n'a été installé.";
const NOT_NEWER: &str =
    "Le fichier téléchargé ne contient pas une version plus récente de Nemos : rien n'a été installé.";
const NO_SPACE: &str = "Pas assez de place sur le disque pour la mise à jour.";
const RECORDING: &str =
    "Une réunion est en cours d'enregistrement : arrête-la avant de mettre à jour.";
const BUSY: &str = "Une mise à jour est déjà en cours.";
const FAILED: &str =
    "La mise à jour n'a pas pu être installée : la version actuelle est conservée.";
const OFFLINE: &str = "Téléchargement impossible : vérifie ta connexion.";

type Quit = Box<dyn Fn() + Send + Sync>;
static QUIT: OnceLock<Quit> = OnceLock::new();

/// The desktop host says how to quit; without it (nemos-server alone) nothing is replaced.
pub fn set_quit(quit: impl Fn() + Send + Sync + 'static) {
    let _ = QUIT.set(Box::new(quit));
}

/// `X.app` when `exe` is `X.app/Contents/MacOS/<program>`.
fn bundle_of(exe: &Path) -> Option<PathBuf> {
    let macos = exe.parent()?;
    let contents = macos.parent()?;
    let app = contents.parent()?;
    let is_bundle = macos.file_name()? == "MacOS"
        && contents.file_name()? == "Contents"
        && app.extension()? == "app";
    is_bundle.then(|| app.to_path_buf())
}

fn installed() -> Option<PathBuf> {
    bundle_of(&std::env::current_exe().ok()?)
}

fn writable(dir: &Path) -> bool {
    static N: AtomicU32 = AtomicU32::new(0);
    let probe = dir.join(format!(
        ".nemos-probe-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    let ok = std::fs::create_dir(&probe).is_ok();
    if ok {
        let _ = std::fs::remove_dir(&probe);
    }
    ok
}

/// Why the app at `bundle` cannot be replaced where it is.
fn location_problem(bundle: &Path) -> Option<&'static str> {
    // App Translocation runs a quarantined app from a random read-only folder
    if bundle
        .components()
        .any(|c| c.as_os_str() == "AppTranslocation")
    {
        return Some(TEMPORARY);
    }
    if bundle.parent().is_some_and(writable) {
        return None;
    }
    Some(if bundle.starts_with("/Volumes") {
        TEMPORARY
    } else {
        READ_ONLY
    })
}

/// Can this installed app be replaced?
pub fn ready() -> bool {
    QUIT.get().is_some() && installed().is_some_and(|b| location_problem(&b).is_none())
}

/// What to tell the user when the one-click update of `latest` (the cached release) is not offered.
pub fn why_not(latest: &Value) -> Option<&'static str> {
    let bundle = installed()?;
    location_problem(&bundle)
        .or_else(|| (latest.get("sigUrl").and_then(Value::as_str) == Some("")).then_some(UNSIGNED))
}

/// `sig` and `key` are the files of `tauri signer`: minisign text, in base64.
fn verify(data: &[u8], sig: &str, key: &str) -> bool {
    let text = |b64: &str| String::from_utf8(crate::base64::decode(b64)).ok();
    let (Some(key), Some(sig)) = (text(key), text(sig)) else {
        return false;
    };
    let (Ok(key), Ok(sig)) = (PublicKey::decode(&key), Signature::decode(&sig)) else {
        return false;
    };
    key.verify(data, &sig, false).is_ok()
}

/// A validly signed but older .dmg (a release may reuse one) must never be installed.
fn check_identity(identifier: &str, version: &str, current: &str) -> Result<(), &'static str> {
    if identifier != IDENTIFIER {
        return Err(FAILED);
    }
    if !updater::newer_than(version, current) {
        return Err(NOT_NEWER);
    }
    Ok(())
}

/// Puts `staged` where `app` is; `app` goes to `old`, and comes back if anything fails.
fn swap(staged: &Path, app: &Path, old: &Path) -> std::io::Result<()> {
    std::fs::rename(app, old)?;
    if let Err(e) = std::fs::rename(staged, app) {
        let _ = std::fs::rename(old, app);
        return Err(e);
    }
    Ok(())
}

fn disk_error(detail: &str) -> String {
    eprintln!("Mise à jour : {detail}");
    if detail.contains("No space left") {
        NO_SPACE.to_owned()
    } else {
        FAILED.to_owned()
    }
}

fn idle() -> Result<(), String> {
    let state = crate::recorder::public_state();
    let on = |k: &str| state.get(k) == Some(&Value::Bool(true));
    if on("recording") || on("stopping") {
        return Err(RECORDING.to_owned());
    }
    Ok(())
}

/// Runs a system tool, with a time limit; its output, or why it failed.
async fn run(program: &str, args: &[&OsStr], seconds: u64) -> Result<String, String> {
    let mut command = tokio::process::Command::new(program);
    command.args(args).stdin(Stdio::null()).kill_on_drop(true);
    let child = command.output();
    let out = tokio::time::timeout(Duration::from_secs(seconds), child)
        .await
        .map_err(|_| format!("{program}: timeout"))?
        .map_err(|e| format!("{program}: {e}"))?;
    if !out.status.success() {
        let why = String::from_utf8_lossy(&out.stderr);
        return Err(format!("{program}: {}", why.trim()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

async fn plist_value(plist: &Path, key: &str) -> Result<String, String> {
    let args = ["-extract", key, "raw", "-o", "-"].map(OsStr::new);
    let mut args = args.to_vec();
    args.push(plist.as_os_str());
    run("plutil", &args, 30).await.map_err(|e| disk_error(&e))
}

async fn replace_from(mount: &Path, app: &Path, current: &str) -> Result<(), String> {
    let source = mount.join(APP_IN_DMG);
    let plist = source.join("Contents").join("Info.plist");
    let identifier = plist_value(&plist, "CFBundleIdentifier").await?;
    let version = plist_value(&plist, "CFBundleShortVersionString").await?;
    check_identity(&identifier, &version, current)?;

    // next to the installed app: the final renames stay on one volume
    let name = app.file_name().and_then(OsStr::to_str).ok_or(FAILED)?;
    let pid = std::process::id();
    let staged = app.with_file_name(format!(".{name}.update-{pid}"));
    let old = app.with_file_name(format!(".{name}.old-{pid}"));
    let _ = std::fs::remove_dir_all(&staged);
    let _ = std::fs::remove_dir_all(&old);

    let done = async {
        run("ditto", &[source.as_os_str(), staged.as_os_str()], 300)
            .await
            .map_err(|e| disk_error(&e))?;
        let args = ["--verify", "--deep", "--strict"].map(OsStr::new);
        let mut args = args.to_vec();
        args.push(staged.as_os_str());
        run("codesign", &args, 120)
            .await
            .map_err(|e| disk_error(&e))?;
        idle()?;
        swap(&staged, app, &old).map_err(|e| disk_error(&e.to_string()))
    }
    .await;
    // after a failure `old` does not exist, after a success `staged` does not
    let _ = std::fs::remove_dir_all(&staged);
    if done.is_ok() {
        let _ = std::fs::remove_dir_all(&old);
    }
    done
}

/// Mounts the verified image without showing it, and replaces `app` with the one it holds.
async fn install_dmg(dmg: &Path, mount: &Path, app: &Path, current: &str) -> Result<(), String> {
    let mut args = [
        "attach",
        "-nobrowse",
        "-readonly",
        "-noautoopen",
        "-mountpoint",
    ]
    .map(OsStr::new)
    .to_vec();
    args.extend([mount.as_os_str(), dmg.as_os_str()]);
    run("hdiutil", &args, 120)
        .await
        .map_err(|e| disk_error(&e))?;
    let done = replace_from(mount, app, current).await;
    let detach = [
        OsStr::new("detach"),
        mount.as_os_str(),
        OsStr::new("-force"),
    ];
    if let Err(e) = run("hdiutil", &detach, 60).await {
        eprintln!("Mise à jour : {e}");
    }
    done
}

/// A file of the release, at most `max` bytes; None when the release does not have it.
async fn download(url: &str, max: usize) -> Result<Option<Vec<u8>>, String> {
    let mut res = reqwest::Client::builder()
        .timeout(Duration::from_secs(300))
        .build()
        .map_err(|_| OFFLINE)?
        .get(url)
        .header("User-Agent", "Nemos-update-check")
        .send()
        .await
        .map_err(|_| OFFLINE)?;
    if res.status().as_u16() == 404 {
        return Ok(None);
    }
    if !res.status().is_success() || !updater::is_github_host(res.url()) {
        return Err(OFFLINE.to_owned());
    }
    let mut out = Vec::new();
    while let Some(chunk) = res.chunk().await.map_err(|_| OFFLINE)? {
        if out.len() + chunk.len() > max {
            return Err(FAILED.to_owned());
        }
        out.extend_from_slice(&chunk);
    }
    Ok(Some(out))
}

/// Waits for this process to leave (it holds the port), then opens the new app.
fn relaunch(app: &Path) -> std::io::Result<()> {
    const SCRIPT: &str = "n=0; while kill -0 \"$0\" 2>/dev/null; do n=$((n+1)); [ $n -gt 300 ] && exit 1; sleep 0.2; done; exec /usr/bin/open -n \"$1\"";
    std::process::Command::new("/bin/sh")
        .args(["-c", SCRIPT])
        .arg(std::process::id().to_string())
        .arg(app)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
}

async fn update(dmg_url: &str, sig_url: &str, current: &str) -> Result<PathBuf, String> {
    let app = installed().ok_or(FAILED)?;
    if let Some(why) = location_problem(&app) {
        return Err(why.to_owned());
    }
    idle()?;
    if sig_url.is_empty() {
        return Err(UNSIGNED.to_owned());
    }
    let sig = download(sig_url, 64 * 1024).await?.ok_or(UNSIGNED)?;
    let bytes = download(dmg_url, MAX_DMG).await?.ok_or(OFFLINE)?;
    if !verify(&bytes, &String::from_utf8_lossy(&sig), PUBLIC_KEY) {
        return Err(BAD_SIGNATURE.to_owned());
    }
    let work = std::env::temp_dir().join(format!("nemos-update-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    let mount = work.join("image");
    let dmg = work.join("Nemos.dmg");
    let written = std::fs::create_dir_all(&mount).and_then(|()| std::fs::write(&dmg, &bytes));
    let done = match written {
        Ok(()) => install_dmg(&dmg, &mount, &app, current).await,
        Err(e) if e.kind() == std::io::ErrorKind::StorageFull => Err(NO_SPACE.to_owned()),
        Err(e) => Err(disk_error(&e.to_string())),
    };
    // never remove_dir_all over an image that would not detach
    let _ = std::fs::remove_file(&dmg);
    let _ = std::fs::remove_dir(&mount);
    let _ = std::fs::remove_dir(&work);
    done.map(|()| app)
}

/// Replaces the installed app with the signed .dmg, then restarts Nemos. Nothing changes on failure.
pub async fn install(dmg_url: &str, sig_url: &str, current: &str) -> Result<(), String> {
    static RUNNING: AtomicBool = AtomicBool::new(false);
    if RUNNING.swap(true, Ordering::SeqCst) {
        return Err(BUSY.to_owned());
    }
    let done = update(dmg_url, sig_url, current).await;
    match done {
        Ok(app) => {
            relaunch(&app).map_err(|e| disk_error(&e.to_string()))?;
            // RUNNING stays set: this Nemos is leaving. The delay lets the page get its answer.
            tokio::spawn(async {
                tokio::time::sleep(Duration::from_millis(800)).await;
                if let Some(quit) = QUIT.get() {
                    quit();
                }
            });
            Ok(())
        }
        Err(e) => {
            RUNNING.store(false, Ordering::SeqCst);
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A throwaway key pair made with `tauri signer generate`, and its signature of DATA.
    const DATA: &[u8] = b"Nemos test disk image\n";
    const KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDRFNTRCOTE3NDEwQUQzQUMKUldTczB3cEJGN2xVVG9Fd0RrRjVVZHp6QU9hTDhwaTFqOG5rLzRpVUxYa3orVVk1SGgyZlpyS3kK";
    const OTHER_KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDZERDkzMDI1MzJCQjI5N0IKUldSN0tic3lKVERaYmZxTGIwVWc1QzhDUFR6bnRRTkkyeWhrVnU0WWpTU3BVYWRoWUFqOERTQmQK";
    const SIG: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVTczB3cEJGN2xVVGpVRXBCT0dXdXJZdFFyN3MxVXhtbzNGZVRtMFExUXp3OGM1WnlBU0ZXZFBiaHBhRVdJYlh3UnpGOU40dWlDL1ZwMkFPRHVYeklZb3J2NXpPcDUzOGdrPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4MDQzMzU5CWZpbGU6ZGF0YS5iaW4KbmRWVjdLMkZySHdCRlR1SHllSVB2SVlxT3ZMRXNXbTlkM055V2FMcUswWC9nY2pVNTcwYlF1RlYrYzZndlNzWCs0K01hRHVoSFRKSUtjTlNFU1hJRFE9PQo=";

    #[test]
    fn accepts_only_the_signed_file_and_key() {
        assert!(verify(DATA, SIG, KEY));
        assert!(verify(DATA, &format!("{SIG}\n"), KEY));
        assert!(!verify(b"Nemos test disk image!\n", SIG, KEY));
        assert!(!verify(DATA, SIG, OTHER_KEY));
        assert!(!verify(DATA, "", KEY));
        assert!(!verify(DATA, "not a signature", KEY));
    }

    #[test]
    fn the_project_key_is_readable_and_did_not_sign_the_test() {
        let text = String::from_utf8(crate::base64::decode(PUBLIC_KEY)).unwrap();
        assert!(PublicKey::decode(&text).is_ok());
        assert!(!verify(DATA, SIG, PUBLIC_KEY));
    }

    #[test]
    fn refuses_another_app_or_a_version_that_is_not_newer() {
        assert_eq!(check_identity(IDENTIFIER, "1.66.0", "1.65.1"), Ok(()));
        assert_eq!(
            check_identity(IDENTIFIER, "1.65.1", "1.65.1"),
            Err(NOT_NEWER)
        );
        assert_eq!(
            check_identity(IDENTIFIER, "1.64.0", "1.65.1"),
            Err(NOT_NEWER)
        );
        assert_eq!(check_identity(IDENTIFIER, "", "1.65.1"), Err(NOT_NEWER));
        assert_eq!(check_identity("other.app", "9.0.0", "1.0.0"), Err(FAILED));
    }

    #[test]
    fn names_match_the_tauri_configuration() {
        let conf: Value =
            serde_json::from_str(include_str!("../../nemos-tauri/tauri.conf.json")).unwrap();
        assert_eq!(conf["identifier"], IDENTIFIER);
        let name = conf["productName"].as_str().unwrap();
        assert_eq!(format!("{name}.app"), APP_IN_DMG);
    }

    #[test]
    fn finds_the_bundle_and_refuses_places_it_cannot_replace() {
        let exe = Path::new("/Applications/Nemos Desktop.app/Contents/MacOS/Nemos");
        assert_eq!(
            bundle_of(exe),
            Some(PathBuf::from("/Applications/Nemos Desktop.app"))
        );
        assert_eq!(bundle_of(Path::new("/repo/target/release/Nemos")), None);

        let dir = tempfile::tempdir().unwrap();
        assert_eq!(location_problem(&dir.path().join("Nemos.app")), None);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
        let moved = dir.path().join("AppTranslocation/x/d/Nemos.app");
        assert_eq!(location_problem(&moved), Some(TEMPORARY));
        let image = Path::new("/Volumes/nemos-absent-image/Nemos.app");
        assert_eq!(location_problem(image), Some(TEMPORARY));
        let locked = dir.path().join("absent/Nemos.app");
        assert_eq!(location_problem(&locked), Some(READ_ONLY));
    }

    #[test]
    fn keeps_the_old_app_when_the_swap_fails() {
        let dir = tempfile::tempdir().unwrap();
        let [app, staged, old] = ["app", "staged", "old"].map(|n| dir.path().join(n));
        std::fs::create_dir(&app).unwrap();
        std::fs::write(app.join("v"), "1").unwrap();
        assert!(swap(&staged, &app, &old).is_err());
        assert_eq!(std::fs::read_to_string(app.join("v")).unwrap(), "1");
        std::fs::create_dir(&staged).unwrap();
        std::fs::write(staged.join("v"), "2").unwrap();
        swap(&staged, &app, &old).unwrap();
        assert_eq!(std::fs::read_to_string(app.join("v")).unwrap(), "2");
        assert_eq!(std::fs::read_to_string(old.join("v")).unwrap(), "1");
    }

    /// The real tools, on the macOS machine of the CI: a small signed app in a real disk image.
    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn replaces_an_app_from_a_disk_image() {
        let dir = tempfile::tempdir().unwrap();
        let make = |root: &Path, version: &str| {
            let app = root.join(APP_IN_DMG);
            std::fs::create_dir_all(app.join("Contents/MacOS")).unwrap();
            std::fs::copy("/usr/bin/true", app.join("Contents/MacOS/Nemos")).unwrap();
            let plist = format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?><plist version=\"1.0\"><dict><key>CFBundleIdentifier</key><string>{IDENTIFIER}</string><key>CFBundleExecutable</key><string>Nemos</string><key>CFBundleShortVersionString</key><string>{version}</string></dict></plist>"
            );
            std::fs::write(app.join("Contents/Info.plist"), plist).unwrap();
            app
        };
        let source = dir.path().join("source");
        let new = make(&source, "2.0.0");
        let installed = make(&dir.path().join("Applications"), "1.0.0");
        let sign = ["--force", "--sign", "-"].map(OsStr::new);
        let mut sign = sign.to_vec();
        sign.push(new.as_os_str());
        run("codesign", &sign, 60).await.unwrap();
        let dmg = dir.path().join("Nemos.dmg");
        let mut create = ["create", "-format", "UDZO", "-srcfolder"]
            .map(OsStr::new)
            .to_vec();
        create.extend([source.as_os_str(), dmg.as_os_str()]);
        run("hdiutil", &create, 120).await.unwrap();
        let mount = dir.path().join("mount");
        std::fs::create_dir(&mount).unwrap();
        let plist = installed.join("Contents/Info.plist");

        let same = install_dmg(&dmg, &mount, &installed, "2.0.0").await;
        assert_eq!(same, Err(NOT_NEWER.to_owned()));
        let kept = plist_value(&plist, "CFBundleShortVersionString").await;
        assert_eq!(kept.unwrap(), "1.0.0");

        install_dmg(&dmg, &mount, &installed, "1.0.0")
            .await
            .unwrap();
        let now = plist_value(&plist, "CFBundleShortVersionString").await;
        assert_eq!(now.unwrap(), "2.0.0");
        // nothing left next to the app
        let parent = installed.parent().unwrap();
        assert_eq!(std::fs::read_dir(parent).unwrap().count(), 1);
    }
}
