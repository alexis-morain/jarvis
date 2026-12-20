// jarvis.log: the app's own log, one line per event, next to Jarvis.exe's own (never what was said).
// Port of server.js `wakeLog`.

use std::io::Write;
use std::path::Path;

/// Appends one line to jarvis.log, rolling it over at 500 kB. Never fails the caller.
pub fn wake_log(data_dir: &Path, msg: &str) {
    let f = data_dir.join("jarvis.log");
    if let Ok(m) = std::fs::metadata(&f) {
        if m.len() > 500_000 {
            let _ = std::fs::remove_file(&f);
        }
    }
    let at = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S");
    let _ = std::fs::create_dir_all(data_dir);
    let eol = if cfg!(windows) { "\r\n" } else { "\n" };
    if let Ok(mut h) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&f)
    {
        let _ = h.write_all(format!("{at} {msg}{eol}").as_bytes());
    }
}
