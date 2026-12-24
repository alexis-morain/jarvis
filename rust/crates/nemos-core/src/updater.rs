// "Is there a newer Nemos?" (issues #20, #84): asks GitHub for the latest release, remembers why a
// check failed, and keeps the release notes of the installed version (#118). Port of updater.js.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use regex::Regex;
use serde_json::{json, Value};

use crate::js::{string, truncate_chars};

/// By its number, which survives a rename of the repository or of the organization.
pub const RELEASES_API: &str = "https://api.github.com/repositories/1482080671/releases/latest";
pub const RELEASES_PAGE: &str = "https://github.com/nemos-suite/nemos-desktop/releases/";
pub const ASSET_PREFIX: &str = "https://github.com/nemos-suite/nemos-desktop/releases/download/";
/// A release published this morning must show up the same day.
pub const UPDATE_EVERY_MS: i64 = 6 * 60 * 60 * 1000;

static LAST_ERROR: Mutex<String> = Mutex::new(String::new());

/// Why the last check failed ("" when it worked).
pub fn last_error() -> String {
    LAST_ERROR.lock().map(|g| g.clone()).unwrap_or_default()
}

fn set_last_error(s: &str) {
    if let Ok(mut g) = LAST_ERROR.lock() {
        *g = s.to_owned();
    }
}

/// The OS name the page expects (process.platform).
pub fn platform() -> &'static str {
    match std::env::consts::OS {
        "windows" => "win32",
        "macos" => "darwin",
        other => other,
    }
}

pub fn is_setup_url(u: &str) -> bool {
    u.starts_with(ASSET_PREFIX) && !u.contains("..")
}

pub fn parse_version(v: &str) -> Option<[i64; 3]> {
    let re = crate::regex_once::optional_regex(r"^v?(\d{1,5})\.(\d{1,5})\.(\d{1,5})$")?;
    let caps = re.captures(v.trim())?;
    Some([
        caps[1].parse().ok()?,
        caps[2].parse().ok()?,
        caps[3].parse().ok()?,
    ])
}

/// Is version `a` strictly above version `b`?
pub fn newer_than(a: &str, b: &str) -> bool {
    let (Some(x), Some(y)) = (parse_version(a), parse_version(b)) else {
        return false;
    };
    for i in 0..3 {
        if x[i] != y[i] {
            return x[i] > y[i];
        }
    }
    false
}

/// What this computer can install. A release published without a macOS machine holds the .dmg of an
/// earlier version: on a Mac, that version is the latest one (macVersion "" = nothing is offered).
pub fn latest_for(latest: &Value, platform: &str) -> Value {
    if latest.is_null() || platform != "darwin" {
        return latest.clone();
    }
    let mac = latest.get("macVersion");
    if mac.is_none() || mac == latest.get("version") {
        return latest.clone();
    }
    let mut out = latest.as_object().cloned().unwrap_or_default();
    out.insert("version".to_owned(), mac.cloned().unwrap_or(Value::Null));
    out.insert("name".to_owned(), json!(""));
    out.insert("notes".to_owned(), json!(""));
    Value::Object(out)
}

fn cache_file(data_dir: &Path) -> PathBuf {
    data_dir.join("mise-a-jour.json")
}

fn saved_file(data_dir: &Path) -> PathBuf {
    data_dir.join("nouveautes.json")
}

pub fn read_cache(data_dir: &Path) -> Value {
    std::fs::read_to_string(cache_file(data_dir))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}))
}

fn write_cache(data_dir: &Path, next: &Value) {
    let _ = std::fs::create_dir_all(data_dir);
    if let Ok(text) = serde_json::to_string_pretty(next) {
        let _ = std::fs::write(cache_file(data_dir), text);
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn iso_now() -> String {
    chrono::DateTime::<chrono::Utc>::from_timestamp_millis(now_ms())
        .unwrap_or_else(|| chrono::DateTime::<chrono::Utc>::from_timestamp(0, 0).unwrap())
        .format("%Y-%m-%dT%H:%M:%S%.3fZ")
        .to_string()
}

/// The state the page shows (server.js `updateState`).
pub fn update_state(
    cache: &Value,
    settings: &Value,
    version: &str,
    platform: &str,
    one_click: bool,
    error: &str,
) -> Value {
    let found = latest_for(cache.get("latest").unwrap_or(&Value::Null), platform);
    let found_version = string(found.get("version"));
    let latest: Option<Value> = if parse_version(&found_version).is_some() {
        Some(found)
    } else {
        None
    };
    let available = latest
        .as_ref()
        .is_some_and(|l| newer_than(&string(l.get("version")), version));
    let latest_out = if available {
        let l = latest.as_ref().unwrap();
        json!({
            "version": string(l.get("version")),
            "name": string(l.get("name")),
            "notes": string(l.get("notes")),
            "url": string(l.get("url")),
            "publishedAt": string(l.get("publishedAt")),
        })
    } else {
        Value::Null
    };
    let skipped =
        available && settings.get("skipVersion").and_then(Value::as_str) == Some(&found_version);
    // a Mac needs the disk image and its signature (#651)
    let installable = latest.as_ref().is_some_and(|l| {
        let has = |k: &str| !string(l.get(k)).is_empty();
        if platform == "darwin" {
            has("dmgUrl") && has("sigUrl")
        } else {
            has("setupUrl")
        }
    });
    json!({
        "current": version,
        "enabled": settings.get("updateCheck") != Some(&Value::Bool(false)),
        "checkedAt": string(cache.get("checkedAt")),
        "error": error,
        "available": available,
        "skipped": skipped,
        "latest": latest_out,
        "platform": platform,
        "oneClick": available && installable && one_click,
    })
}

/// Downloads the installer of `version` and starts it: it stops this Nemos, replaces it and restarts it.
pub async fn install(url: &str, version: &str) -> Result<(), String> {
    const OFFLINE: &str = "Téléchargement impossible : vérifie ta connexion.";
    let res = reqwest::Client::builder()
        .timeout(Duration::from_secs(300))
        .build()
        .map_err(|_| OFFLINE)?
        .get(url)
        .header("User-Agent", "Nemos-update-check")
        .send()
        .await
        .map_err(|_| OFFLINE)?;
    if !res.status().is_success() || !is_github_host(res.url()) {
        return Err(OFFLINE.to_owned());
    }
    let bytes = res.bytes().await.map_err(|_| OFFLINE)?;
    if !is_program(&bytes) {
        return Err("Le fichier téléchargé n'est pas valide.".to_owned());
    }
    let file = std::env::temp_dir().join(format!("Nemos-Desktop-Setup-{version}.exe"));
    std::fs::write(&file, &bytes).map_err(|e| e.to_string())?;
    // Tauri's NSIS installer: /P = progress window only, /R = start the app again, /UPDATE = keep the shortcuts
    std::process::Command::new(&file)
        .args(["/P", "/R", "/UPDATE"])
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// GitHub sends a release's files from its own download servers.
pub(crate) fn is_github_host(url: &reqwest::Url) -> bool {
    let host = url.host_str().unwrap_or("");
    ["github.com", "githubusercontent.com"]
        .iter()
        .any(|d| host == *d || host.ends_with(&format!(".{d}")))
}

/// "MZ", and not a short error page: a Windows program.
fn is_program(bytes: &[u8]) -> bool {
    bytes.len() >= 100 * 1024 && bytes.starts_with(b"MZ")
}

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|_| "offline".to_owned())
}

/// The GitHub API answer, or the reason and HTTP status it failed with.
async fn via_api() -> Result<Value, (String, u16)> {
    let client = client().map_err(|e| (e, 0))?;
    let res = client
        .get(RELEASES_API)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", "Nemos-update-check")
        .send()
        .await
        .map_err(|e| (transport_reason(&e), 0))?;
    let status = res.status().as_u16();
    if !res.status().is_success() {
        return Err((format!("HTTP {status}"), status));
    }
    let r: Value = res
        .json()
        .await
        .map_err(|_| ("invalid response".to_owned(), 0))?;
    let tag = string(r.get("tag_name"));
    let version = if parse_version(&tag).is_some() {
        tag.trim_start_matches('v').to_owned()
    } else {
        String::new()
    };
    let draft = r.get("draft").and_then(Value::as_bool).unwrap_or(false);
    let prerelease = r
        .get("prerelease")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if version.is_empty() || draft || prerelease {
        return Err(("invalid response".to_owned(), 0));
    }
    let assets = r
        .get("assets")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let asset = assets.iter().find(|a| {
        string(a.get("name")) == "Nemos-Desktop-Setup.exe"
            && is_setup_url(&string(a.get("browser_download_url")))
    });
    let dmg = assets
        .iter()
        .find(|a| string(a.get("name")) == "Nemos-Desktop-macOS.dmg");
    let reused = dmg.map(|d| string(d.get("label"))).and_then(|label| {
        Regex::new(r"\((\d{1,5}\.\d{1,5}\.\d{1,5})\)")
            .ok()
            .and_then(|re| re.captures(&label).map(|c| c[1].to_owned()))
    });
    let url_of = |name: &str| {
        assets
            .iter()
            .find(|a| string(a.get("name")) == name)
            .map(|a| string(a.get("browser_download_url")))
            .filter(|u| is_setup_url(u))
            .unwrap_or_default()
    };
    let page = string(r.get("html_url"));
    Ok(json!({
        "version": version,
        "name": truncate_chars(&string(r.get("name")), 200),
        "notes": truncate_chars(&string(r.get("body")), 6000),
        "url": if page.starts_with(RELEASES_PAGE) { page } else { format!("{RELEASES_PAGE}latest") },
        "setupUrl": asset.map(|a| string(a.get("browser_download_url"))).unwrap_or_default(),
        "macVersion": if dmg.is_none() { String::new() } else { reused.unwrap_or_else(|| version.clone()) },
        "dmgUrl": url_of("Nemos-Desktop-macOS.dmg"),
        "sigUrl": url_of("Nemos-Desktop-macOS.dmg.sig"),
        "publishedAt": string(r.get("published_at")),
    }))
}

fn transport_reason(e: &reqwest::Error) -> String {
    if e.is_timeout() {
        return "timeout".to_owned();
    }
    "offline".to_owned()
}

/// The public "latest release" page redirects to the tag and has no rate limit (the API allows 60
/// anonymous requests an hour per IP address).
async fn via_redirect() -> Result<Value, (String, u16)> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| (e.to_string(), 0))?;
    let res = client
        .get(format!("{RELEASES_PAGE}latest"))
        .header("User-Agent", "Nemos-update-check")
        .send()
        .await
        .map_err(|e| (transport_reason(&e), 0))?;
    let location = res
        .headers()
        .get("location")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_owned();
    let Some(caps) = Regex::new(r"/releases/tag/v?(\d{1,5}\.\d{1,5}\.\d{1,5})$")
        .ok()
        .and_then(|re| re.captures(&location))
    else {
        return Err(("invalid response".to_owned(), 0));
    };
    let version = caps[1].to_owned();
    Ok(json!({
        "version": version,
        "name": "",
        "notes": "",
        "url": format!("{RELEASES_PAGE}tag/v{version}"),
        "setupUrl": format!("{ASSET_PREFIX}v{version}/Nemos-Desktop-Setup.exe"),
        "macVersion": "",
        "publishedAt": "",
    }))
}

async fn fetch_latest() -> Result<Value, String> {
    match via_api().await {
        Ok(v) => Ok(v),
        Err((reason, status)) => {
            if status == 403 || status == 429 || status >= 500 {
                if let Ok(v) = via_redirect().await {
                    return Ok(v);
                }
            }
            Err(reason)
        }
    }
}

/// Checks for a newer release; a fresh cached answer is reused unless `force`.
pub async fn check(data_dir: &Path, settings: &Value, force: bool, max_age_ms: i64) -> Value {
    let enabled = settings.get("updateCheck") != Some(&Value::Bool(false));
    let cache = read_cache(data_dir);
    if !force && !enabled {
        return cache;
    }
    if !force {
        let checked = string(cache.get("checkedAt"));
        if let Ok(t) = chrono::DateTime::parse_from_rfc3339(&checked) {
            if now_ms() - t.timestamp_millis() < max_age_ms {
                return cache;
            }
        }
    }
    match fetch_latest().await {
        Ok(latest) => {
            let next = json!({ "checkedAt": iso_now(), "latest": latest });
            write_cache(data_dir, &next);
            set_last_error("");
            next
        }
        Err(reason) => {
            set_last_error(&reason);
            cache
        }
    }
}

/// The release notes of the installed version (#118): from the update cache when it holds that very
/// release, from nouveautes.json, else from the GitHub release tagged v<version>. Never fails.
pub async fn whats_new(data_dir: &Path, version: &str) -> Value {
    let out = |notes: &str| json!({ "version": version, "notes": truncate_chars(notes, 6000) });
    let cache = read_cache(data_dir);
    if let Some(l) = cache.get("latest") {
        let notes = string(l.get("notes"));
        if string(l.get("version")) == version && !notes.is_empty() {
            return out(&notes);
        }
    }
    let saved: Value = std::fs::read_to_string(saved_file(data_dir))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .unwrap_or_else(|| json!({}));
    let saved_notes = string(saved.get("notes"));
    if string(saved.get("version")) == version && !saved_notes.is_empty() {
        return out(&saved_notes);
    }
    if parse_version(version).is_none() {
        return out("");
    }
    let Ok(client) = client() else {
        return out("");
    };
    let Ok(res) = client
        .get(format!(
            "https://api.github.com/repositories/1482080671/releases/tags/v{version}"
        ))
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", "Nemos-update-check")
        .send()
        .await
    else {
        return out("");
    };
    if !res.status().is_success() {
        return out("");
    }
    let Ok(r) = res.json::<Value>().await else {
        return out("");
    };
    let notes = truncate_chars(&string(r.get("body")), 6000);
    if !notes.is_empty() {
        // Only a success is cached: a failure is retried next launch.
        let _ = std::fs::create_dir_all(data_dir);
        if let Ok(text) = serde_json::to_string(&json!({ "version": version, "notes": notes })) {
            let _ = std::fs::write(saved_file(data_dir), text);
        }
    }
    out(&notes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions() {
        assert!(newer_than("1.2.3", "1.2.2"));
        assert!(newer_than("v2.0.0", "1.9.9"));
        assert!(!newer_than("1.2.3", "1.2.3"));
        assert!(!newer_than("1.2", "1.2.3"));
        assert!(parse_version("v12.0.5").is_some());
        assert!(parse_version("nope").is_none());
    }

    #[test]
    fn refuses_a_download_that_is_not_a_program() {
        let mut exe = vec![0u8; 100 * 1024];
        assert!(!is_program(&exe));
        exe[..2].copy_from_slice(b"MZ");
        assert!(is_program(&exe));
        assert!(!is_program(b"MZ"));
    }

    #[test]
    fn accepts_only_the_official_setup_url() {
        assert!(is_setup_url(&format!(
            "{ASSET_PREFIX}v1.0.0/Nemos-Desktop-Setup.exe"
        )));
        assert!(!is_setup_url(
            "https://evil.example/Nemos-Desktop-Setup.exe"
        ));
        assert!(!is_setup_url(&format!(
            "{ASSET_PREFIX}../x/Nemos-Desktop-Setup.exe"
        )));
    }

    #[test]
    fn builds_the_state_from_a_cache() {
        let cache = json!({
            "checkedAt": "2026-01-01T00:00:00.000Z",
            "latest": { "version": "9.9.9", "name": "N", "notes": "x", "url": "u", "setupUrl": "", "publishedAt": "p" },
        });
        let st = json!({ "updateCheck": true, "skipVersion": "9.9.9" });
        let s = update_state(&cache, &st, "1.0.0", "linux", false, "");
        assert_eq!(s["available"], true);
        assert_eq!(s["skipped"], true);
        assert_eq!(s["latest"]["version"], "9.9.9");
        assert_eq!(s["oneClick"], false);
        // a macOS release reused for another version hides it
        let cache = json!({ "latest": { "version": "9.9.9", "macVersion": "8.8.8" } });
        let s = update_state(&cache, &json!({}), "1.0.0", "darwin", false, "");
        assert_eq!(s["available"], true);
        assert_eq!(s["latest"]["version"], "8.8.8");
    }

    #[test]
    fn offers_a_mac_one_click_only_with_a_signed_image() {
        let state = |sig: &str| {
            let cache = json!({ "latest": { "version": "9.9.9", "setupUrl": "s", "dmgUrl": "d", "sigUrl": sig } });
            update_state(&cache, &json!({}), "1.0.0", "darwin", true, "")["oneClick"].clone()
        };
        assert_eq!(state("s"), true);
        assert_eq!(state(""), false);
    }
}
