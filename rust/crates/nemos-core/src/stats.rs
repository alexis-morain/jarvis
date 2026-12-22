// Local usage counters (statistiques.json). Nothing here is ever sent anywhere.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use chrono::{DateTime, NaiveDate, Utc};
use serde_json::{json, Map, Value};

pub const MAX_SEGMENT_SECONDS: f64 = 120.0;
pub const STATS_FILE: &str = "statistiques.json";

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

fn num(v: Option<&Value>) -> f64 {
    let n = v.map(to_number).unwrap_or(f64::NAN);
    if n.is_finite() && n > 0.0 {
        n
    } else {
        0.0
    }
}

fn num_number(n: f64) -> f64 {
    if n.is_finite() && n > 0.0 {
        n
    } else {
        0.0
    }
}

fn stored_number(obj: &Map<String, Value>, key: &str) -> f64 {
    obj.get(key)
        .map(to_number)
        .filter(|n| n.is_finite())
        .unwrap_or(0.0)
}

fn month_key(now: DateTime<Utc>) -> String {
    now.format("%Y-%m").to_string()
}

fn parse_since(raw: &str) -> Option<DateTime<Utc>> {
    if let Ok(dt) = DateTime::parse_from_rfc3339(raw) {
        return Some(dt.with_timezone(&Utc));
    }
    if let Ok(date) = NaiveDate::parse_from_str(raw, "%Y-%m-%d") {
        if let Some(naive) = date.and_hms_opt(0, 0, 0) {
            return Some(naive.and_utc());
        }
    }
    None
}

fn iso_now() -> String {
    Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

pub struct Stats {
    data_dir: PathBuf,
    data: Option<Map<String, Value>>,
    seed: Option<Box<dyn Fn() -> Value + Send + Sync>>,
}

impl Stats {
    pub fn new(data_dir: impl Into<PathBuf>) -> Self {
        Self {
            data_dir: data_dir.into(),
            data: None,
            seed: None,
        }
    }

    pub fn with_seed<F>(data_dir: impl Into<PathBuf>, seed: F) -> Self
    where
        F: Fn() -> Value + Send + Sync + 'static,
    {
        Self {
            data_dir: data_dir.into(),
            data: None,
            seed: Some(Box::new(seed)),
        }
    }

    pub fn set_seed<F>(&mut self, seed: F)
    where
        F: Fn() -> Value + Send + Sync + 'static,
    {
        self.seed = Some(Box::new(seed));
    }

    pub fn file(&self) -> PathBuf {
        self.data_dir.join(STATS_FILE)
    }

    fn read_file(&self) -> Option<Map<String, Value>> {
        let text = fs::read_to_string(self.file()).ok()?;
        match serde_json::from_str::<Value>(&text).ok()? {
            Value::Object(map) => Some(map),
            _ => None,
        }
    }

    fn seed_data(&self) -> Map<String, Value> {
        let seed_value = self.seed.as_ref().map(|f| f()).unwrap_or_else(|| json!({}));
        let seed_obj = seed_value.as_object();
        let since = seed_obj
            .and_then(|o| o.get("since"))
            .filter(|v| is_truthy(v))
            .cloned()
            .unwrap_or_else(|| Value::String(iso_now()));
        let meetings = seed_obj
            .and_then(|o| o.get("meetings"))
            .filter(|v| is_truthy(v))
            .cloned()
            .unwrap_or_else(|| Value::Object(Map::new()));
        let dialogues = seed_obj
            .and_then(|o| o.get("dialogues"))
            .map(|v| num(Some(v)))
            .unwrap_or(0.0);
        let mut data = Map::new();
        data.insert("since".to_owned(), since);
        data.insert("words".to_owned(), Value::Object(Map::new()));
        data.insert("timedWords".to_owned(), Value::from(0));
        data.insert("timedSeconds".to_owned(), Value::from(0));
        data.insert("meetings".to_owned(), meetings);
        data.insert("dialogues".to_owned(), number_value(dialogues));
        data
    }

    fn load(&mut self) -> &mut Map<String, Value> {
        if self.data.is_none() {
            let mut dirty = false;
            let mut data = match self.read_file() {
                Some(map) => map,
                None => {
                    dirty = true;
                    self.seed_data()
                }
            };
            if !data.get("words").is_some_and(Value::is_object) {
                data.insert("words".to_owned(), Value::Object(Map::new()));
                dirty = true;
            }
            if !data.get("meetings").is_some_and(Value::is_object) {
                data.insert("meetings".to_owned(), Value::Object(Map::new()));
                dirty = true;
            }
            self.data = Some(data);
            if dirty {
                self.save();
            }
        }
        self.data
            .as_mut()
            .expect("stats data initialized just above")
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

    pub fn add_dictation(&mut self, words: f64, seconds: f64, now: DateTime<Utc>) {
        let w = num_number(words).floor();
        if w == 0.0 {
            return;
        }
        let s = num_number(seconds).min(MAX_SEGMENT_SECONDS);
        let key = month_key(now);
        {
            let data = self.load();
            let words_obj = data
                .get_mut("words")
                .and_then(Value::as_object_mut)
                .expect("words map kept in load");
            let previous = words_obj.get(&key).map(to_number).unwrap_or(0.0);
            let previous = if previous.is_finite() { previous } else { 0.0 };
            words_obj.insert(key, number_value(previous + w));
            if s >= 1.0 {
                let timed_words = stored_number(data, "timedWords") + w;
                data.insert("timedWords".to_owned(), number_value(timed_words));
                let timed_seconds = stored_number(data, "timedSeconds") + s;
                data.insert("timedSeconds".to_owned(), number_value(timed_seconds));
            }
        }
        self.save();
    }

    pub fn add_dialogue(&mut self) {
        {
            let data = self.load();
            let dialogues = stored_number(data, "dialogues") + 1.0;
            data.insert("dialogues".to_owned(), number_value(dialogues));
        }
        self.save();
    }

    pub fn set_meeting(&mut self, id: &str, seconds: f64) {
        let valid = (1..=80).contains(&id.chars().count())
            && id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
        if !valid {
            return;
        }
        {
            let data = self.load();
            let meetings = data
                .get_mut("meetings")
                .and_then(Value::as_object_mut)
                .expect("meetings map kept in load");
            let value = num_number(seconds).round();
            meetings.insert(id.to_owned(), number_value(value));
        }
        self.save();
    }

    pub fn view(&mut self, now: DateTime<Utc>) -> Value {
        let data = self.load();
        let words_obj = data.get("words").and_then(Value::as_object);
        let total: f64 = words_obj
            .map(|m| m.values().map(to_number).filter(|n| n.is_finite()).sum())
            .unwrap_or(0.0);
        let words_month = words_obj
            .and_then(|m| m.get(&month_key(now)))
            .map(to_number)
            .filter(|n| n.is_finite())
            .unwrap_or(0.0);
        let since_raw = data.get("since").cloned().unwrap_or(Value::Null);
        let days = since_raw
            .as_str()
            .and_then(parse_since)
            .map(|d| (now - d).num_milliseconds() as f64 / 86_400_000.0)
            .map(|days| days.floor().max(0.0) as i64)
            .unwrap_or(0);
        let timed_words = stored_number(data, "timedWords");
        let timed_seconds = stored_number(data, "timedSeconds");
        let wpm = if timed_seconds >= 10.0 {
            (timed_words / (timed_seconds / 60.0)).round()
        } else {
            0.0
        };
        let meetings_obj = data.get("meetings").and_then(Value::as_object);
        let meeting_count = meetings_obj.map(|m| m.len()).unwrap_or(0);
        let meeting_seconds: f64 = meetings_obj
            .map(|m| m.values().map(to_number).filter(|n| n.is_finite()).sum())
            .unwrap_or(0.0);
        let dialogues = data
            .get("dialogues")
            .map(|v| {
                let n = to_number(v);
                if n.is_finite() {
                    number_value(n)
                } else {
                    Value::from(0)
                }
            })
            .unwrap_or_else(|| Value::from(0));
        let mut out = Map::new();
        out.insert("since".to_owned(), since_raw);
        out.insert("days".to_owned(), Value::from(days));
        out.insert(
            "dictation".to_owned(),
            json!({
                "words": number_value(total),
                "wordsMonth": number_value(words_month),
                "wpm": number_value(wpm),
            }),
        );
        out.insert(
            "meetings".to_owned(),
            json!({
                "count": meeting_count,
                "seconds": number_value(meeting_seconds),
            }),
        );
        out.insert("dialogues".to_owned(), dialogues);
        Value::Object(out)
    }
}

fn is_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|x| x != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// Used by tests and callers that just need the default file path.
pub fn stats_file(data_dir: &Path) -> PathBuf {
    data_dir.join(STATS_FILE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    fn dt(raw: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(raw)
            .unwrap()
            .with_timezone(&Utc)
    }

    #[test]
    fn counts_dictation_dialogues_and_meetings() {
        let dir = tempfile::tempdir().unwrap();
        let seeded = Arc::new(AtomicUsize::new(0));
        let seeded_clone = seeded.clone();
        let seed = move || {
            seeded_clone.fetch_add(1, Ordering::SeqCst);
            json!({
                "since": "2026-10-01T08:00:00.000Z",
                "meetings": { "a1": 600, "b2": 1800 },
                "dialogues": 7,
            })
        };
        let now = dt("2026-12-07T10:00:00Z");
        let mut s = Stats::with_seed(dir.path(), seed.clone());
        let v = s.view(now);
        assert_eq!(seeded.load(Ordering::SeqCst), 1);
        assert_eq!(v["meetings"], json!({"count": 2, "seconds": 2400}));
        assert_eq!(v["dialogues"], 7);
        assert_eq!(v["days"], 67);
        assert_eq!(
            v["dictation"],
            json!({"words": 0, "wordsMonth": 0, "wpm": 0})
        );

        s.add_dictation(60.0, 30.0, dt("2026-11-20T10:00:00Z"));
        s.add_dictation(90.0, 30.0, now);
        s.add_dictation(0.0, 5.0, now);
        s.add_dictation(10.0, 0.0, now);
        s.add_dialogue();
        s.set_meeting("a1", 900.0);
        s.set_meeting("../x", 5.0);
        let v = s.view(now);
        assert_eq!(v["dictation"]["words"], 160);
        assert_eq!(v["dictation"]["wordsMonth"], 100);
        assert_eq!(v["dictation"]["wpm"], 150);
        assert_eq!(v["dialogues"], 8);
        assert_eq!(v["meetings"], json!({"count": 2, "seconds": 2700}));

        let mut again = Stats::with_seed(dir.path(), seed);
        assert_eq!(seeded.load(Ordering::SeqCst), 1);
        assert_eq!(again.view(now)["dictation"]["words"], 160);
    }

    #[test]
    fn broken_file_is_rebuilt_from_seed_and_numbers_are_coerced() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(stats_file(dir.path()), "garbage").unwrap();
        let mut s = Stats::with_seed(
            dir.path(),
            || json!({"since": "2026-10-01T08:00:00.000Z", "dialogues": "7"}),
        );
        let now = dt("2026-12-07T10:00:00Z");
        assert_eq!(s.view(now)["dialogues"], 7);
        s.add_dictation(5.9, 1.0, now);
        let saved: Value =
            serde_json::from_str(&fs::read_to_string(stats_file(dir.path())).unwrap()).unwrap();
        assert_eq!(saved["words"]["2026-12"], 5);
        assert_eq!(saved["timedWords"], 5);
        assert_eq!(saved["timedSeconds"], 1);
    }

    #[test]
    fn invalid_dates_and_missing_fields_are_safe() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            stats_file(dir.path()),
            r#"{"since":"not-a-date","words":{"2026-12":3},"timedWords":0,"timedSeconds":0,"meetings":{},"dialogues":2}"#,
        )
        .unwrap();
        let mut s = Stats::new(dir.path());
        let v = s.view(dt("2026-12-07T10:00:00Z"));
        assert_eq!(v["days"], 0);
        assert_eq!(v["dictation"]["words"], 3);
        assert_eq!(v["dictation"]["wordsMonth"], 3);
    }
}
