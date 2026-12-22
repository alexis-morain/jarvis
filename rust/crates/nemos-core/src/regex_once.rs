use regex::Regex;
use std::sync::OnceLock;

/// Static regex compiled once; returns None when the pattern is invalid (never for our literals).
pub fn optional_regex(pattern: &str) -> Option<&'static Regex> {
    use std::collections::HashMap;
    use std::sync::Mutex;
    static CACHE: OnceLock<Mutex<HashMap<String, &'static Regex>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = cache.lock().ok()?;
    if let Some(re) = guard.get(pattern) {
        return Some(*re);
    }
    let re = Regex::new(pattern).ok()?;
    let leaked: &'static Regex = Box::leak(Box::new(re));
    guard.insert(pattern.to_owned(), leaked);
    Some(leaked)
}
