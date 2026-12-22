// What Nemos keeps on the disk (#409): old update installers to clean up, and the space used per
// category. Port of disk-usage.js.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

fn installer_re() -> &'static regex::Regex {
    crate::regex_once::optional_regex(r"(?i)^(?:Nemos-Desktop|Jarvis)-Setup-.*\.exe$").unwrap()
}

fn mtime_ms(p: &Path) -> i64 {
    std::fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Deletes the Nemos-Desktop-Setup-*.exe left in a folder by one-click updates. `keep` is a file name never
/// to delete; a file newer than `keep_recent_ms` may still be running.
pub fn clean_installers(dir: &str, keep: &str, now_ms: i64, keep_recent_ms: i64) -> Value {
    let mut removed = 0u64;
    let mut bytes = 0u64;
    let Ok(rd) = std::fs::read_dir(dir) else {
        return json!({ "removed": removed, "bytes": bytes });
    };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if !installer_re().is_match(&name) || name == keep {
            continue;
        }
        let file = Path::new(dir).join(&name);
        let Ok(st) = std::fs::metadata(&file) else {
            continue;
        };
        if !st.is_file() || now_ms - mtime_ms(&file) < keep_recent_ms {
            continue;
        }
        // still running or held by an antivirus: it fails, and is retried at the next start
        if std::fs::remove_file(&file).is_ok() {
            removed += 1;
            bytes += st.len();
        }
    }
    json!({ "removed": removed, "bytes": bytes })
}

/// The size of a folder, without following links; stops after `max_entries` so a huge folder cannot
/// freeze the server.
pub fn folder_size(dir: &str, skip: &[String], max_entries: usize) -> Value {
    let mut bytes = 0u64;
    let mut files = 0u64;
    let mut entries = 0usize;
    let mut partial = false;
    let norm = |p: &str| -> String {
        let s = crate::app_code::absolutize(p).to_string_lossy().to_string();
        if cfg!(windows) {
            s.to_lowercase()
        } else {
            s
        }
    };
    let skipped: Vec<String> = skip.iter().map(|d| norm(d)).collect();
    let mut stack: Vec<PathBuf> = vec![PathBuf::from(dir)];
    while let Some(d) = stack.pop() {
        if skipped.contains(&norm(&d.to_string_lossy())) {
            continue;
        }
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            entries += 1;
            if entries > max_entries {
                partial = true;
                stack.clear();
                break;
            }
            let p = d.join(e.file_name());
            let Ok(ft) = e.file_type() else {
                continue;
            };
            if ft.is_dir() {
                stack.push(p);
            } else if ft.is_file() {
                if let Ok(m) = e.metadata() {
                    bytes += m.len();
                    files += 1;
                }
            }
        }
    }
    json!({ "bytes": bytes, "files": files, "partial": partial })
}

fn installers_size(dir: &str) -> (u64, u64) {
    let mut bytes = 0u64;
    let mut files = 0u64;
    let Ok(rd) = std::fs::read_dir(dir) else {
        return (bytes, files);
    };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if installer_re().is_match(&name) {
            if let Ok(m) = e.metadata() {
                bytes += m.len();
                files += 1;
            }
        }
    }
    (bytes, files)
}

/// The folders of this computer, by category (server.js `diskPlaces`).
pub fn places(data_dir: &Path, public_dir: &Path, notes: &str) -> Value {
    let app = public_dir
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| public_dir.to_path_buf());
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_default();
    let state = std::env::var("JARVIS_STATE").unwrap_or_else(|_| {
        if cfg!(windows) {
            let local =
                std::env::var("LOCALAPPDATA").unwrap_or_else(|_| format!("{home}/AppData/Local"));
            format!("{local}/Jarvis")
        } else if cfg!(target_os = "macos") {
            format!("{home}/Library/Application Support/Jarvis")
        } else {
            let xdg =
                std::env::var("XDG_STATE_HOME").unwrap_or_else(|_| format!("{home}/.local/state"));
            format!("{xdg}/jarvis")
        }
    });
    json!({
        "app": app.to_string_lossy(),
        "data": data_dir.to_string_lossy(),
        "notes": notes,
        "whisper": data_dir.join("whisper").to_string_lossy(),
        "browser": Path::new(&state).join(if cfg!(windows) { "Navigateur" } else { "browser" }).to_string_lossy(),
        "temp": std::env::temp_dir().to_string_lossy(),
    })
}

/// The space used, category by category (disk-usage.js `usage`).
pub fn usage(places: &Value) -> Value {
    let get = |k: &str| crate::js::string(places.get(k));
    let mut rows: Vec<Value> = Vec::new();
    let exists = |d: &str| !d.is_empty() && Path::new(d).exists();
    let mut add = |id: &str, dir: &str, skip: Vec<String>| {
        if exists(dir) {
            let mut r = folder_size(dir, &skip, 200_000);
            if let Some(o) = r.as_object_mut() {
                o.insert("id".to_owned(), json!(id));
                o.insert("dir".to_owned(), json!(dir));
            }
            rows.push(r);
        }
    };
    let (app, data, notes, whisper, browser, temp) = (
        get("app"),
        get("data"),
        get("notes"),
        get("whisper"),
        get("browser"),
        get("temp"),
    );
    // a source install keeps its data in the app folder: then one row, "data", counts both
    let same = !app.is_empty()
        && !data.is_empty()
        && crate::app_code::absolutize(&app)
            .to_string_lossy()
            .to_lowercase()
            == crate::app_code::absolutize(&data)
                .to_string_lossy()
                .to_lowercase();
    if !same {
        add(
            "app",
            &app,
            [&data, &notes, &whisper]
                .iter()
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
                .collect(),
        );
    }
    add("whisper", &whisper, Vec::new());
    add("notes", &notes, Vec::new());
    add("browser", &browser, Vec::new());
    add(
        "data",
        &data,
        [&notes, &whisper, &browser]
            .iter()
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .collect(),
    );
    if !temp.is_empty() {
        let (bytes, files) = installers_size(&temp);
        if files > 0 {
            rows.push(json!({ "id": "installers", "dir": temp, "bytes": bytes, "files": files }));
        }
    }
    let total: u64 = rows
        .iter()
        .map(|r| r.get("bytes").and_then(Value::as_u64).unwrap_or(0))
        .sum();
    json!({ "rows": rows, "total": total })
}
