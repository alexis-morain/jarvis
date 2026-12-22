// Opens a web link in the system's default browser (open-url.js, #179), not in the window Nemos
// runs in. Only plain http(s) addresses; the page posts them to POST /api/open-url.

use serde_json::{json, Map, Value};

/// The cleaned-up address, or `None` when it must not be opened.
pub fn check_url(raw: &str) -> Option<String> {
    let s = raw.trim();
    if s.is_empty() || s.chars().count() > 6000 {
        return None;
    }
    let lower = s.to_lowercase();
    let rest = lower
        .strip_prefix("http://")
        .or_else(|| lower.strip_prefix("https://"))?;
    // No user or password, and a hostname is present.
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    // `href` is percent-encoded: no space, quote or control character reaches the command line.
    if s.chars().any(|c| c.is_whitespace() || "\"<>\\".contains(c)) {
        return None;
    }
    Some(s.to_owned())
}

/// The program and its arguments; never through a shell. `os` is `std::env::consts::OS`, not Node's
/// "win32" and "darwin": with those, Windows and macOS looked for xdg-open and no link opened.
pub fn command(url: &str, os: &str) -> (String, Vec<String>) {
    match os {
        "windows" => (
            "rundll32.exe".to_owned(),
            vec!["url.dll,FileProtocolHandler".to_owned(), url.to_owned()],
        ),
        "macos" => ("open".to_owned(), vec![url.to_owned()]),
        _ => ("xdg-open".to_owned(), vec![url.to_owned()]),
    }
}

/// `{ ok: true }` or `{ error }`; xdg-open may wait for the browser, so the child is left running.
pub async fn open_url(raw: &str) -> Map<String, Value> {
    let Some(url) = check_url(raw) else {
        return json!({ "error": "Adresse refusée : seuls les liens http et https s'ouvrent." })
            .as_object()
            .unwrap()
            .clone();
    };
    let (cmd, args) = command(&url, std::env::consts::OS);
    let spawned = std::process::Command::new(&cmd)
        .args(&args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    match spawned {
        Ok(_) => json!({ "ok": true }).as_object().unwrap().clone(),
        Err(_) => json!({ "error": "Impossible d'ouvrir le navigateur." })
            .as_object()
            .unwrap()
            .clone(),
    }
}

/// `{ status, body }` shaped like open-url's caller in server.js.
pub async fn route(raw: &str) -> (u16, Value) {
    let out = open_url(raw).await;
    let status = if out.contains_key("error") { 400 } else { 200 };
    (status, Value::Object(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_everything_but_plain_http() {
        assert_eq!(
            check_url("https://example.com/a?b=1").as_deref(),
            Some("https://example.com/a?b=1")
        );
        assert_eq!(
            check_url("http://localhost:3000/").as_deref(),
            Some("http://localhost:3000/")
        );
        assert!(check_url("file:///etc/passwd").is_none());
        assert!(check_url("javascript:alert(1)").is_none());
        assert!(check_url("").is_none());
        assert!(check_url("https://user:pw@example.com").is_none());
        assert!(check_url("https://example.com/a b").is_none());
        assert!(check_url(&format!("https://example.com/{}", "a".repeat(6000))).is_none());
    }

    #[test]
    fn picks_the_system_opener() {
        assert_eq!(command("https://x.test", "windows").0, "rundll32.exe");
        assert_eq!(command("https://x.test", "macos").0, "open");
        assert_eq!(command("https://x.test", "linux").0, "xdg-open");
        let here = command("https://x.test", std::env::consts::OS).0;
        assert_eq!(here == "xdg-open", cfg!(target_os = "linux"));
    }
}
