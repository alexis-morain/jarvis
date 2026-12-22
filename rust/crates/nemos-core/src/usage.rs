// Requests and tokens sent to each AI service, per model and per day (consommation-ia.json).
// Days and minutes are UTC, like the free tiers' resets.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use chrono::{DateTime, NaiveDate, SecondsFormat, Utc};
use serde_json::{json, Map, Value};

pub const LIMIT_FIELDS: [&str; 6] = [
    "requestsDay",
    "tokensDay",
    "requestsMinute",
    "tokensMinute",
    "audioSecondsHour",
    "audioSecondsDay",
];
pub const USAGE_FILE: &str = "consommation-ia.json";

fn string_to_number(s: &str) -> f64 {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return 0.0;
    }
    trimmed.parse::<f64>().unwrap_or(f64::NAN)
}

fn to_number(v: &Value) -> f64 {
    match v {
        Value::Null => 0.0,
        Value::Bool(b) => {
            if *b {
                1.0
            } else {
                0.0
            }
        }
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::String(s) => string_to_number(s),
        Value::Array(items) => {
            if items.is_empty() {
                0.0
            } else if items.len() == 1 {
                match &items[0] {
                    Value::Null => 0.0,
                    other => to_number(other),
                }
            } else {
                f64::NAN
            }
        }
        Value::Object(_) => f64::NAN,
    }
}

fn is_truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(_)) | Some(Value::Object(_)) => true,
    }
}

fn str_or_empty(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::Bool(false)) => String::new(),
        Some(Value::Number(n)) => {
            if n.as_f64() == Some(0.0) {
                String::new()
            } else {
                n.to_string()
            }
        }
        Some(Value::String(s)) => s.clone(),
        Some(Value::Bool(true)) => "true".to_owned(),
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| match item {
                Value::Null => String::new(),
                other => str_or_empty(Some(other)),
            })
            .collect::<Vec<_>>()
            .join(","),
        Some(Value::Object(_)) => "[object Object]".to_owned(),
    }
}

fn number_value(x: f64) -> Value {
    if !x.is_finite() {
        return Value::Null;
    }
    if x == x.trunc() && x >= i64::MIN as f64 && x <= i64::MAX as f64 {
        Value::from(x as i64)
    } else {
        serde_json::Number::from_f64(x)
            .map(Value::Number)
            .unwrap_or(Value::Null)
    }
}

/// usage-counter's num(): finite, positive numbers are rounded, anything else is zero.
fn num_f64(n: f64) -> f64 {
    if n.is_finite() && n > 0.0 {
        n.round()
    } else {
        0.0
    }
}

fn round_ms(x: f64) -> i64 {
    let rounded = (x * 1000.0).round();
    if rounded.is_finite() && rounded >= i64::MIN as f64 && rounded <= i64::MAX as f64 {
        rounded as i64
    } else {
        0
    }
}

fn round_to_i64(x: f64) -> i64 {
    if x.is_finite() && x >= i64::MIN as f64 && x <= i64::MAX as f64 {
        x.round() as i64
    } else {
        0
    }
}

fn is_plain_decimal(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.is_empty() {
        return false;
    }
    let mut i = 0;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i == 0 {
        return false;
    }
    if i == bytes.len() {
        return true;
    }
    if bytes[i] != b'.' {
        return false;
    }
    i += 1;
    let frac_start = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    i > frac_start && i == bytes.len()
}

/// "2m59.56s", "7.66s", "1h0m0s" → milliseconds, or 0.
pub fn reset_ms(v: &str) -> i64 {
    let s = v.trim();
    if is_plain_decimal(s) {
        if let Ok(seconds) = s.parse::<f64>() {
            return round_ms(seconds);
        }
        return 0;
    }
    let mut total = 0.0f64;
    let mut rest = s;
    let mut parts = 0usize;
    while !rest.is_empty() {
        let bytes = rest.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if i == 0 {
            return 0;
        }
        if i < bytes.len() && bytes[i] == b'.' {
            i += 1;
            let frac_start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            if i == frac_start {
                return 0;
            }
        }
        let Ok(value) = rest[..i].parse::<f64>() else {
            return 0;
        };
        let unit_rest = &rest[i..];
        let (multiplier, consumed) = if unit_rest.starts_with("ms") {
            (1.0, 2usize)
        } else if unit_rest.starts_with('s') {
            (1000.0, 1usize)
        } else if unit_rest.starts_with('m') {
            (60_000.0, 1usize)
        } else if unit_rest.starts_with('h') {
            (3_600_000.0, 1usize)
        } else {
            return 0;
        };
        total += value * multiplier;
        rest = &unit_rest[consumed..];
        parts += 1;
        if parts > 10_000 {
            return 0;
        }
    }
    if parts == 0 {
        0
    } else {
        round_to_i64(total)
    }
}

/// JavaScript parseInt(value, 10) on the prefix of a string.
fn parse_int_prefix(raw: &str) -> Option<i64> {
    let s = raw.trim_start();
    let bytes = s.as_bytes();
    if bytes.is_empty() {
        return None;
    }
    let mut i = 0usize;
    let mut negative = false;
    if bytes[i] == b'-' {
        negative = true;
        i += 1;
    } else if bytes[i] == b'+' {
        i += 1;
    }
    let start = i;
    let mut value: i128 = 0;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        value = value
            .saturating_mul(10)
            .saturating_add((bytes[i] - b'0') as i128);
        i += 1;
    }
    if i == start {
        return None;
    }
    let signed = if negative { -value } else { value };
    let clamped = signed.clamp(i64::MIN as i128, i64::MAX as i128) as i64;
    Some(clamped)
}

fn parse_int_value(v: Option<&Value>) -> Option<i64> {
    match v {
        Some(Value::String(s)) => parse_int_prefix(s),
        Some(Value::Number(n)) => parse_int_prefix(&n.to_string()),
        _ => None,
    }
}

fn header_text(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(other) => {
            if let Some(n) = other.as_f64() {
                n.to_string()
            } else {
                String::new()
            }
        }
    }
}

fn header_get<'a>(obj: &'a Map<String, Value>, name: &str) -> Option<&'a Value> {
    if let Some(v) = obj.get(name) {
        return Some(v);
    }
    obj.iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v)
}

/// What the service says is left of its request quota from rate-limit headers; null if silent.
pub fn remaining_of<'a>(headers: impl Into<Option<&'a Value>>, t: i64) -> Value {
    remaining_of_ref(headers.into(), t)
}

fn remaining_of_ref(headers: Option<&Value>, t: i64) -> Value {
    let Some(obj) = headers.and_then(Value::as_object) else {
        return Value::Null;
    };
    let Some(left) = parse_int_value(header_get(obj, "x-ratelimit-remaining-requests")) else {
        return Value::Null;
    };
    if left < 0 {
        return Value::Null;
    }
    let limit = parse_int_value(header_get(obj, "x-ratelimit-limit-requests"))
        .filter(|n| *n > 0)
        .unwrap_or(0);
    let ms = reset_ms(&header_text(header_get(obj, "x-ratelimit-reset-requests")));
    let reset_at = if ms != 0 { t.saturating_add(ms) } else { 0 };
    json!({
        "requests": left,
        "limit": limit,
        "at": t,
        "resetAt": reset_at,
    })
}

pub fn limit_key(provider: &str, base_url: &str, model: &str) -> String {
    let mut key = format!("{provider}|{base_url}");
    if !model.is_empty() {
        let truncated: String = model.chars().take(200).collect();
        key.push('|');
        key.push_str(&truncated);
    }
    key
}

/// The per-model plafonds of one card: { model: limits }.
pub fn model_limits<'a>(
    all: impl Into<Option<&'a Value>>,
    provider: &str,
    base_url: &str,
) -> Value {
    model_limits_ref(all.into(), provider, base_url)
}

fn model_limits_ref(all: Option<&Value>, provider: &str, base_url: &str) -> Value {
    let mut out = Map::new();
    let Some(obj) = all.and_then(Value::as_object) else {
        return Value::Object(out);
    };
    let prefix = format!("{}|", limit_key(provider, base_url, ""));
    for (key, value) in obj {
        if let Some(rest) = key.strip_prefix(&prefix) {
            if !rest.is_empty() {
                out.insert(rest.to_owned(), value.clone());
            }
        }
    }
    Value::Object(out)
}

/// Only whole positive numbers up to 1e12 are kept; null when nothing is left.
pub fn clean_limits<'a>(raw: impl Into<Option<&'a Value>>) -> Value {
    clean_limits_ref(raw.into())
}

fn clean_limits_ref(raw: Option<&Value>) -> Value {
    let Some(obj) = raw.and_then(Value::as_object) else {
        return Value::Null;
    };
    let mut out = Map::new();
    for field in LIMIT_FIELDS {
        let Some(value) = obj.get(field) else {
            continue;
        };
        let n = to_number(value).round();
        if n.is_finite() && n > 0.0 && n <= 1e12 {
            out.insert(field.to_owned(), Value::from(n as i64));
        }
    }
    if out.is_empty() {
        Value::Null
    } else {
        Value::Object(out)
    }
}

fn valid_limit_key(key: &str) -> bool {
    let Some(pipe) = key.find('|') else {
        return false;
    };
    let prefix = &key[..pipe];
    let len = prefix.chars().count();
    (1..=40).contains(&len)
        && prefix
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

pub fn clean_all_limits<'a>(raw: impl Into<Option<&'a Value>>) -> Value {
    clean_all_limits_ref(raw.into())
}

fn clean_all_limits_ref(raw: Option<&Value>) -> Value {
    let mut out = Map::new();
    let Some(obj) = raw.and_then(Value::as_object) else {
        return Value::Object(out);
    };
    for (key, value) in obj {
        if !valid_limit_key(key) {
            continue;
        }
        let clean = clean_limits_ref(Some(value));
        if !clean.is_null() {
            out.insert(key.clone(), clean);
        }
    }
    Value::Object(out)
}

fn day_of(ms: i64) -> String {
    DateTime::from_timestamp_millis(ms)
        .map(|d| d.format("%Y-%m-%d").to_string())
        .unwrap_or_default()
}

fn day_start_ms(day: &str) -> Option<i64> {
    NaiveDate::parse_from_str(day, "%Y-%m-%d")
        .ok()
        .and_then(|d| d.and_hms_opt(0, 0, 0))
        .map(|n| n.and_utc().timestamp_millis())
}

fn iso_from_ms(ms: i64) -> String {
    DateTime::from_timestamp_millis(ms)
        .map(|d| d.to_rfc3339_opts(SecondsFormat::Millis, true))
        .unwrap_or_default()
}

fn round_one_decimal(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

fn stored_num(obj: &Map<String, Value>, key: &str) -> f64 {
    obj.get(key)
        .map(to_number)
        .filter(|n| n.is_finite())
        .unwrap_or(0.0)
}

pub struct Usage {
    data_dir: PathBuf,
    data: Option<Map<String, Value>>,
    now_fn: Arc<dyn Fn() -> i64 + Send + Sync>,
}

impl Usage {
    pub fn new(data_dir: impl Into<PathBuf>) -> Self {
        Self {
            data_dir: data_dir.into(),
            data: None,
            now_fn: Arc::new(|| Utc::now().timestamp_millis()),
        }
    }

    pub fn with_clock<F>(data_dir: impl Into<PathBuf>, now: F) -> Self
    where
        F: Fn() -> i64 + Send + Sync + 'static,
    {
        Self {
            data_dir: data_dir.into(),
            data: None,
            now_fn: Arc::new(now),
        }
    }

    pub fn file(&self) -> PathBuf {
        self.data_dir.join(USAGE_FILE)
    }

    fn load(&mut self) -> &mut Map<String, Value> {
        if self.data.is_none() {
            let parsed = fs::read_to_string(self.file())
                .ok()
                .and_then(|text| serde_json::from_str::<Value>(&text).ok())
                .and_then(|value| match value {
                    Value::Object(map) => Some(map),
                    _ => None,
                });
            self.data = Some(parsed.unwrap_or_default());
        }
        self.data
            .as_mut()
            .expect("usage data initialized just above")
    }

    fn save(&self) {
        let Some(data) = &self.data else {
            return;
        };
        let Ok(text) = serde_json::to_string(&Value::Object(data.clone())) else {
            return;
        };
        let result = (|| -> io::Result<()> {
            fs::create_dir_all(&self.data_dir)?;
            let file = self.file();
            let tmp = PathBuf::from(format!("{}.tmp", file.display()));
            fs::write(&tmp, text)?;
            fs::rename(&tmp, &file)
        })();
        let _ = result;
    }

    /// Records one service call. `item` needs { provider, baseUrl?, model? };
    /// `extra` may carry { requests, audioSeconds, headers }.
    pub fn record(&mut self, item: &Value, tokens: f64, extra: &Value) {
        let Some(item_obj) = item.as_object() else {
            return;
        };
        let provider = str_or_empty(item_obj.get("provider"));
        if provider.is_empty() || provider == "chrome" {
            return;
        }
        let base_url = str_or_empty(item_obj.get("baseUrl"));
        let model = str_or_empty(item_obj.get("model"));
        let key = format!("{provider}|{base_url}|{model}");
        let t = (self.now_fn)();
        let day = day_of(t);
        let minute = t.div_euclid(60_000);
        let hour = t.div_euclid(3_600_000);
        let extra_obj = extra.as_object();
        let n = extra_obj
            .and_then(|o| o.get("requests"))
            .map(|v| num_f64(to_number(v)))
            .unwrap_or(0.0)
            .max(1.0);
        let audio_raw = extra_obj
            .and_then(|o| o.get("audioSeconds"))
            .map(to_number)
            .filter(|x| x.is_finite())
            .unwrap_or(0.0)
            .max(0.0);
        let tk = num_f64(tokens);
        let left = remaining_of_ref(extra_obj.and_then(|o| o.get("headers")), t);
        {
            let data = self.load();
            let mut entry = match data.get(&key).cloned() {
                Some(Value::Object(map)) => map,
                _ => {
                    let mut map = Map::new();
                    map.insert("provider".to_owned(), Value::String(provider.clone()));
                    map.insert("baseUrl".to_owned(), Value::String(base_url.clone()));
                    map.insert("model".to_owned(), Value::String(model.clone()));
                    map
                }
            };
            let same_day = entry
                .get("day")
                .and_then(Value::as_str)
                .is_some_and(|d| d == day);
            if !same_day {
                entry.insert("day".to_owned(), Value::String(day));
                entry.insert("requests".to_owned(), Value::from(0));
                entry.insert("tokens".to_owned(), Value::from(0));
                entry.insert("audioSeconds".to_owned(), Value::from(0));
            }
            let same_minute = entry
                .get("minute")
                .and_then(Value::as_f64)
                .is_some_and(|m| m == minute as f64);
            if !same_minute {
                entry.insert("minute".to_owned(), Value::from(minute));
                entry.insert("minuteRequests".to_owned(), Value::from(0));
                entry.insert("minuteTokens".to_owned(), Value::from(0));
            }
            let same_hour = entry
                .get("hour")
                .and_then(Value::as_f64)
                .is_some_and(|h| h == hour as f64);
            if !same_hour {
                entry.insert("hour".to_owned(), Value::from(hour));
                entry.insert("hourAudioSeconds".to_owned(), Value::from(0));
            }
            let requests = stored_num(&entry, "requests") + n;
            let minute_requests = stored_num(&entry, "minuteRequests") + n;
            let tokens_total = stored_num(&entry, "tokens") + tk;
            let minute_tokens = stored_num(&entry, "minuteTokens") + tk;
            entry.insert("requests".to_owned(), number_value(requests));
            entry.insert("minuteRequests".to_owned(), number_value(minute_requests));
            entry.insert("tokens".to_owned(), number_value(tokens_total));
            entry.insert("minuteTokens".to_owned(), number_value(minute_tokens));
            let audio_seconds = round_one_decimal(stored_num(&entry, "audioSeconds") + audio_raw);
            let hour_audio = round_one_decimal(stored_num(&entry, "hourAudioSeconds") + audio_raw);
            entry.insert("audioSeconds".to_owned(), number_value(audio_seconds));
            entry.insert("hourAudioSeconds".to_owned(), number_value(hour_audio));
            if !left.is_null() {
                entry.insert("remaining".to_owned(), left);
            }
            data.insert(key, Value::Object(entry));
            // Forget what is older than a week.
            let stale: Vec<String> = data
                .iter()
                .filter_map(|(k, v)| {
                    let entry_day = v
                        .as_object()
                        .and_then(|o| o.get("day"))
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let start = day_start_ms(entry_day).unwrap_or(0);
                    if (t - start) > 7 * 86_400_000 {
                        Some(k.clone())
                    } else {
                        None
                    }
                })
                .collect();
            for k in stale {
                data.remove(&k);
            }
        }
        self.save();
    }

    fn today_filtered(&mut self, provider: &str, base_url: Option<&str>) -> Vec<Value> {
        let t = (self.now_fn)();
        let day = day_of(t);
        let minute = t.div_euclid(60_000);
        let hour = t.div_euclid(3_600_000);
        let entries: Vec<Map<String, Value>> = {
            let data = self.load();
            data.values()
                .filter_map(Value::as_object)
                .cloned()
                .collect()
        };
        let mut out = Vec::new();
        for e in entries {
            if str_or_empty(e.get("provider")) != provider {
                continue;
            }
            if let Some(wanted) = base_url {
                if str_or_empty(e.get("baseUrl")) != wanted {
                    continue;
                }
            }
            if e.get("day").and_then(Value::as_str) != Some(day.as_str()) {
                continue;
            }
            let minute_matches = e
                .get("minute")
                .and_then(Value::as_f64)
                .is_some_and(|m| m == minute as f64);
            let hour_matches = e
                .get("hour")
                .and_then(Value::as_f64)
                .is_some_and(|h| h == hour as f64);
            let mut row = Map::new();
            row.insert(
                "model".to_owned(),
                e.get("model").cloned().unwrap_or(Value::Null),
            );
            row.insert(
                "requests".to_owned(),
                e.get("requests").cloned().unwrap_or(Value::from(0)),
            );
            row.insert(
                "tokens".to_owned(),
                e.get("tokens").cloned().unwrap_or(Value::from(0)),
            );
            row.insert(
                "minuteRequests".to_owned(),
                if minute_matches {
                    e.get("minuteRequests").cloned().unwrap_or(Value::from(0))
                } else {
                    Value::from(0)
                },
            );
            row.insert(
                "minuteTokens".to_owned(),
                if minute_matches {
                    e.get("minuteTokens").cloned().unwrap_or(Value::from(0))
                } else {
                    Value::from(0)
                },
            );
            if is_truthy(e.get("audioSeconds")) {
                row.insert(
                    "audioSeconds".to_owned(),
                    e.get("audioSeconds").cloned().unwrap_or(Value::from(0)),
                );
                row.insert(
                    "hourAudioSeconds".to_owned(),
                    if hour_matches {
                        e.get("hourAudioSeconds")
                            .filter(|v| is_truthy(Some(v)))
                            .cloned()
                            .unwrap_or(Value::from(0))
                    } else {
                        Value::from(0)
                    },
                );
            }
            if let Some(Value::Object(r)) = e.get("remaining") {
                let r_at = r.get("at").map(to_number).unwrap_or(f64::NAN);
                let fresh = (t as f64 - r_at) < 86_400_000.0;
                let reset_truthy = is_truthy(r.get("resetAt"));
                let reset_ok = if reset_truthy {
                    let reset_at = r.get("resetAt").map(to_number).unwrap_or(f64::NAN);
                    (t as f64) < reset_at
                } else {
                    true
                };
                if fresh && reset_ok {
                    let reset_at_text = if reset_truthy {
                        let ms = r.get("resetAt").map(to_number).unwrap_or(f64::NAN);
                        if ms.is_finite() {
                            iso_from_ms(ms as i64)
                        } else {
                            String::new()
                        }
                    } else {
                        String::new()
                    };
                    row.insert(
                        "remaining".to_owned(),
                        json!({
                            "requests": r.get("requests").cloned().unwrap_or(Value::Null),
                            "limit": r.get("limit").cloned().unwrap_or(Value::Null),
                            "resetAt": reset_at_text,
                        }),
                    );
                }
            }
            out.push(Value::Object(row));
        }
        out
    }

    /// Today's rows of one provider. Some("") / "" filters on an empty address; None means all
    /// addresses (memory.js baseUrl === null behavior).
    pub fn today<'a>(
        &mut self,
        provider: &str,
        base_url: impl Into<Option<&'a str>>,
    ) -> Vec<Value> {
        let wanted = base_url.into();
        let wanted_owned = wanted.map(ToOwned::to_owned);
        self.today_filtered(provider, wanted_owned.as_deref())
    }

    /// Today's rows of one provider across all addresses.
    pub fn today_any(&mut self, provider: &str) -> Vec<Value> {
        self.today_filtered(provider, None)
    }

    pub fn clear(&mut self, provider: &str) {
        {
            let data = self.load();
            data.retain(|_, v| {
                v.as_object()
                    .map(|o| str_or_empty(o.get("provider")) != provider)
                    .unwrap_or(false)
            });
        }
        self.save();
    }
}

/// Default file path helper for callers that only have the data directory.
pub fn file_path(data_dir: &Path) -> PathBuf {
    data_dir.join(USAGE_FILE)
}

/// Unused by default; kept for symmetry with older caller helpers.
#[allow(dead_code)]
pub fn by_key(keys: &HashMap<String, String>, key: &str) -> String {
    keys.get(key).cloned().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::atomic::{AtomicI64, Ordering};

    #[test]
    fn reset_and_limit_helpers_match_node() {
        assert_eq!(reset_ms("2m59.56s"), 179_560);
        assert_eq!(reset_ms("1h0m0s"), 3_600_000);
        assert_eq!(reset_ms("n'importe quoi"), 0);
        assert_eq!(reset_ms("7.66s"), 7_660);
        assert_eq!(reset_ms("12"), 12_000);
        assert_eq!(remaining_of(&json!({}), 1_000), Value::Null);
        assert!(LIMIT_FIELDS.contains(&"audioSecondsHour"));
        assert!(LIMIT_FIELDS.contains(&"audioSecondsDay"));
        assert_eq!(
            clean_limits(Some(&json!({"audioSecondsHour": "1800", "requestsDay": 0}))),
            json!({"audioSecondsHour": 1800})
        );
        assert_eq!(clean_limits(&json!({})), Value::Null);
        let all = json!({
            "groq|https://api.groq.com": {"requestsDay": 100, "tokensDay": 0},
            "bad key": {"requestsDay": 5},
            "groq|https://api.groq.com|whisper": {"requestsMinute": 2},
        });
        let cleaned = clean_all_limits(&all);
        assert_eq!(
            cleaned,
            json!({
                "groq|https://api.groq.com": {"requestsDay": 100},
                "groq|https://api.groq.com|whisper": {"requestsMinute": 2},
            })
        );
        assert_eq!(clean_all_limits(Some(&all)), cleaned);
        assert_eq!(
            limit_key("groq", "https://api.groq.com", ""),
            "groq|https://api.groq.com"
        );
        assert_eq!(
            limit_key("groq", "https://api.groq.com", "whisper"),
            "groq|https://api.groq.com|whisper"
        );
        assert_eq!(
            model_limits(&cleaned, "groq", "https://api.groq.com"),
            json!({"whisper": {"requestsMinute": 2}})
        );
    }

    #[test]
    fn record_today_rollover_remaining_and_clear() {
        let dir = tempfile::tempdir().unwrap();
        let t = Arc::new(AtomicI64::new(
            DateTime::parse_from_rfc3339("2026-12-14T14:10:00Z")
                .unwrap()
                .timestamp_millis(),
        ));
        let clock = t.clone();
        let mut u = Usage::with_clock(dir.path(), move || clock.load(Ordering::SeqCst));
        let whisper = json!({"provider": "groq", "model": "whisper-large-v3"});
        u.record(
            &whisper,
            0.0,
            &json!({
                "requests": 2,
                "audioSeconds": 30,
                "headers": {
                    "x-ratelimit-remaining-requests": "58",
                    "x-ratelimit-limit-requests": "100",
                    "x-ratelimit-reset-requests": "3h0m0s",
                },
            }),
        );
        u.record(&whisper, 0.0, &json!({"audioSeconds": 15.2}));
        let rows = u.today("groq", "");
        assert_eq!(rows.len(), 1);
        let row = &rows[0];
        assert_eq!(row["requests"], 3);
        assert_eq!(row["audioSeconds"], 45.2);
        assert_eq!(row["hourAudioSeconds"], 45.2);
        let reset_at = t.load(Ordering::SeqCst) + 3 * 3_600_000;
        assert_eq!(
            row["remaining"],
            json!({"requests": 58, "limit": 100, "resetAt": iso_from_ms(reset_at)})
        );

        // Next hour: hourly audio restarts, day keeps counting; remaining still valid.
        t.fetch_add(3_600_000, Ordering::SeqCst);
        let rows = u.today("groq", "");
        let row = &rows[0];
        assert_eq!(row["hourAudioSeconds"], 0);
        assert_eq!(row["audioSeconds"], 45.2);
        assert!(row.get("remaining").is_some());
        assert_eq!(row["minuteRequests"], 0);

        // Past reset: the service's figure is dropped.
        t.fetch_add(2 * 3_600_000 + 1000, Ordering::SeqCst);
        let rows = u.today("groq", "");
        assert!(rows[0].get("remaining").is_none());

        // Other provider/address filters.
        assert!(u.today("groq", "https://other.example").is_empty());
        assert!(u.today("openai", "").is_empty());
        assert_eq!(u.today_any("groq").len(), 1);

        u.clear("groq");
        assert!(u.today("groq", "").is_empty());
        let saved: Value = serde_json::from_str(&fs::read_to_string(u.file()).unwrap()).unwrap();
        assert_eq!(saved, json!({}));
    }

    #[test]
    fn kinds_of_extra_and_week_cleanup() {
        let dir = tempfile::tempdir().unwrap();
        let t = Arc::new(AtomicI64::new(1_800_000_000_000));
        let clock = t.clone();
        let mut u = Usage::with_clock(dir.path(), move || clock.load(Ordering::SeqCst));
        let item = json!({
            "provider": "custom",
            "baseUrl": "https://ia.example",
            "model": "m1",
        });
        u.record(&item, 123.4, &json!({}));
        let row = u.today("custom", "https://ia.example")[0].clone();
        assert_eq!(row["requests"], 1);
        assert_eq!(row["tokens"], 123);
        let row2 = u.today_any("custom")[0].clone();
        assert_eq!(row2["model"], "m1");
        assert!(u.today("custom", "").is_empty());

        // chrome calls are ignored.
        u.record(&json!({"provider": "chrome"}), 10.0, &json!({}));
        assert!(u.today_any("chrome").is_empty());

        // Older than a week is removed on the next record.
        t.fetch_add(8 * 86_400_000, Ordering::SeqCst);
        u.record(&item, 1.0, &json!({}));
        let rows = u.today("custom", "https://ia.example");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["requests"], 1);
        assert_eq!(rows[0]["tokens"], 1);
    }
}
