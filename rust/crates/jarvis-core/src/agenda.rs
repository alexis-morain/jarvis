// Agenda: an iCal feed kept in memory and summarised for the assistant's prompt.
// The iCal URL is a secret: it stays in agenda.json and never goes back to the page.
// Port of agenda.js; same parsing, recurrence rules, cache and prompt summary.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, NaiveTime, Offset, Timelike};
use chrono_tz::Tz;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const DEFAULT_TZ: Tz = chrono_tz::Europe::Paris;
pub const REFRESH_MS: i64 = 5 * 60 * 1000;
pub const DAY: i64 = 86_400_000;
const FETCH_TIMEOUT_SECS: u64 = 15;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Person {
    pub name: String,
    pub email: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub id: String,
    pub title: String,
    pub start: String,
    pub end: String,
    pub all_day: bool,
    pub location: String,
    pub description: String,
    pub organizer: Option<Person>,
    pub attendees: Vec<Person>,
    pub link: String,
    // Kept for filtering and the prompt summary; never serialised.
    #[serde(skip)]
    pub start_ms: i64,
    #[serde(skip)]
    pub end_ms: i64,
}

/// Shape returned by GET /api/agenda, without the secret URL.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgendaView {
    pub configured: bool,
    pub error: String,
    pub updated_at: i64,
    pub events: Vec<Event>,
    pub me: Vec<String>,
}

#[derive(Clone, Debug, Default)]
struct Cache {
    events: Vec<Event>,
    updated_at: i64,
    error: String,
    me: Vec<String>,
}

#[derive(Clone, Debug)]
struct Line {
    name: String,
    params: HashMap<String, String>,
    value: String,
}

/// One VEVENT as read from the feed, before recurrence expansion.
#[derive(Clone, Debug, Default)]
pub struct RawEvent {
    uid: String,
    title: String,
    description: String,
    location: String,
    conference: String,
    status: String,
    dtstart: Option<Line>,
    dtend: Option<Line>,
    duration: String,
    rrule: String,
    recurrence_id: Option<Line>,
    exdates: Vec<Line>,
    organizer: Option<Person>,
    attendees: Vec<Person>,
}

// ---- helpers ----

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn regex<'a>(cell: &'a OnceLock<Regex>, pattern: &str) -> Option<&'a Regex> {
    if let Some(r) = cell.get() {
        return Some(r);
    }
    let r = Regex::new(pattern).ok()?;
    let _ = cell.set(r);
    cell.get()
}

fn iso(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|d| d.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string())
        .unwrap_or_default()
}

fn percent_decode(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = s.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    Some(String::from_utf8_lossy(&out).into_owned())
}

// ---- iCal parsing ----

/// Unfolds continuation lines, like agenda.js parseLines().
fn unfold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\r' && chars.peek() == Some(&'\n') {
            let mut look = chars.clone();
            look.next();
            match look.peek() {
                Some(' ') | Some('\t') => {
                    chars.next();
                    chars.next();
                }
                _ => out.push(c),
            }
        } else if c == '\n' {
            let mut look = chars.clone();
            match look.peek() {
                Some(' ') | Some('\t') => {
                    chars.next();
                }
                _ => out.push(c),
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn parse_lines(text: &str) -> Vec<Line> {
    let unfolded = unfold(text);
    let mut out = Vec::new();
    for raw in unfolded.split('\n') {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if line.is_empty() {
            continue;
        }
        let mut idx = line.len();
        let mut in_quote = false;
        for (i, c) in line.char_indices() {
            if c == '"' {
                in_quote = !in_quote;
            } else if c == ':' && !in_quote {
                idx = i;
                break;
            }
        }
        let head = &line[..idx];
        let value = if idx < line.len() {
            &line[idx + 1..]
        } else {
            ""
        };
        let mut parts = head.split(';');
        let name = parts.next().unwrap_or("").to_uppercase();
        let mut params = HashMap::new();
        for p in parts {
            if let Some(j) = p.find('=') {
                if j > 0 {
                    let mut val = &p[j + 1..];
                    if let Some(stripped) = val.strip_prefix('"') {
                        val = stripped;
                    }
                    if let Some(stripped) = val.strip_suffix('"') {
                        val = stripped;
                    }
                    params.insert(p[..j].to_uppercase(), val.to_owned());
                }
            }
        }
        out.push(Line {
            name,
            params,
            value: value.to_owned(),
        });
    }
    out
}

pub fn unescape_text(v: &str) -> String {
    // \n or \N becomes a newline, then \, \; and \\ become the character itself.
    let mut first = String::with_capacity(v.len());
    let mut it = v.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.peek() {
                Some('n') | Some('N') => {
                    it.next();
                    first.push('\n');
                }
                _ => first.push('\\'),
            }
        } else {
            first.push(c);
        }
    }
    let mut out = String::with_capacity(first.len());
    let mut it = first.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.peek().copied() {
                Some(x @ (',' | ';' | '\\')) => {
                    it.next();
                    out.push(x);
                }
                _ => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn person(l: &Line) -> Person {
    let email = match l.value.get(..7) {
        Some(head) if head.eq_ignore_ascii_case("mailto:") => {
            l.value.get(7..).unwrap_or("").to_owned()
        }
        _ => l.value.clone(),
    };
    let cn = l.params.get("CN").cloned().unwrap_or_default();
    let name = if !cn.is_empty() && cn != email {
        cn
    } else {
        String::new()
    };
    Person { name, email }
}

pub fn parse_ics(text: &str) -> Vec<RawEvent> {
    let mut events = Vec::new();
    let mut cur: Option<RawEvent> = None;
    let mut depth: i32 = 0;
    for l in parse_lines(text) {
        if l.name == "BEGIN" && l.value == "VEVENT" {
            cur = Some(RawEvent::default());
            depth = 0;
            continue;
        }
        if cur.is_none() {
            continue;
        }
        if l.name == "BEGIN" {
            depth += 1;
            continue;
        }
        if l.name == "END" && l.value != "VEVENT" {
            depth -= 1;
            continue;
        }
        if l.name == "END" && l.value == "VEVENT" {
            if let Some(done) = cur.take() {
                events.push(done);
            }
            continue;
        }
        if depth > 0 {
            continue;
        }
        let Some(e) = cur.as_mut() else {
            continue;
        };
        let name = l.name.clone();
        match name.as_str() {
            "UID" => e.uid = l.value,
            "SUMMARY" => e.title = unescape_text(&l.value),
            "DESCRIPTION" => e.description = unescape_text(&l.value),
            "LOCATION" => e.location = unescape_text(&l.value),
            "X-GOOGLE-CONFERENCE" => e.conference = l.value,
            "STATUS" => e.status = l.value.to_uppercase(),
            "DTSTART" => e.dtstart = Some(l),
            "DTEND" => e.dtend = Some(l),
            "DURATION" => e.duration = l.value,
            "RRULE" => e.rrule = l.value,
            "RECURRENCE-ID" => e.recurrence_id = Some(l),
            "EXDATE" => e.exdates.push(l),
            "ORGANIZER" => e.organizer = Some(person(&l)),
            "ATTENDEE" => e.attendees.push(person(&l)),
            _ => {}
        }
    }
    events
}

// The calendar owner's address (#452), so the user is not listed among their own guests: Google names the
// primary calendar after it (X-WR-CALNAME) and puts it in the iCal URL (/calendar/ical/<address>/private-…).
pub fn owner_emails(text: &str, url: &str) -> Vec<String> {
    static MAIL: OnceLock<Regex> = OnceLock::new();
    let is_mail = |s: &str| -> bool {
        regex(&MAIL, "^[^s@/]+@[^s@/]+.[^s@/]+$").is_some_and(|re| re.is_match(s))
    };
    let mut out: Vec<String> = Vec::new();
    let mut push = |value: String| {
        if !out.contains(&value) {
            out.push(value);
        }
    };
    let lines = parse_lines(text);
    if let Some(line) = lines.iter().find(|l| l.name == "X-WR-CALNAME") {
        let value = line.value.trim();
        if is_mail(value) {
            push(value.to_lowercase());
        }
    }
    if let Ok(parsed) = url::Url::parse(url) {
        for seg in parsed.path().split('/') {
            if let Some(decoded) = percent_decode(seg) {
                if is_mail(&decoded) {
                    push(decoded.to_lowercase());
                }
            }
        }
    }
    out
}

// ---- dates and time zones ----

struct Wall {
    wall: NaiveDateTime,
    all_day: bool,
    utc: bool,
}

// Recurrences are computed on wall-clock times stored as UTC, so DST changes do not shift them.
fn wall_from_value(v: &str) -> Option<Wall> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = regex(
        &RE,
        r"^(\d{4})(\d{2})(\d{2})(?:T(\d{2})(\d{2})(\d{2})(Z)?)?$",
    )?;
    let caps = re.captures(v.trim())?;
    let num =
        |i: usize| -> Option<i64> { caps.get(i).and_then(|m| m.as_str().parse::<i64>().ok()) };
    let y = num(1)?;
    let mo = num(2)?;
    let d = num(3)?;
    let h = num(4).unwrap_or(0);
    let mi = num(5).unwrap_or(0);
    let s = num(6).unwrap_or(0);
    let date = NaiveDate::from_ymd_opt(
        i32::try_from(y).ok()?,
        u32::try_from(mo).ok()?,
        u32::try_from(d).ok()?,
    )?;
    let time = NaiveTime::from_hms_opt(
        u32::try_from(h).ok()?,
        u32::try_from(mi).ok()?,
        u32::try_from(s).ok()?,
    )?;
    Some(Wall {
        wall: date.and_time(time),
        all_day: caps.get(4).is_none(),
        utc: caps.get(7).is_some(),
    })
}

fn valid_tz(name: &str) -> Tz {
    Tz::from_str(name.trim()).unwrap_or(DEFAULT_TZ)
}

fn tz_offset_ms(ms: i64, tz: Tz) -> i64 {
    match chrono::DateTime::from_timestamp_millis(ms) {
        Some(dt) => dt.with_timezone(&tz).offset().fix().local_minus_utc() as i64 * 1000,
        None => 0,
    }
}

fn wall_to_ms(wall: NaiveDateTime, tz: Tz) -> i64 {
    let guess = wall.and_utc().timestamp_millis();
    let mut ms = guess - tz_offset_ms(guess, tz);
    // Second pass: the offset can differ on the other side of a DST change.
    ms = guess - tz_offset_ms(ms, tz);
    ms
}

fn prop_to_ms(prop: &Line, fallback: Tz) -> Option<(i64, bool)> {
    let w = wall_from_value(&prop.value)?;
    if w.utc {
        return Some((w.wall.and_utc().timestamp_millis(), false));
    }
    let tz = prop
        .params
        .get("TZID")
        .map(|s| valid_tz(s))
        .unwrap_or(fallback);
    Some((wall_to_ms(w.wall, tz), w.all_day))
}

fn duration_ms(d: &str) -> i64 {
    static RE: OnceLock<Regex> = OnceLock::new();
    let Some(re) = regex(
        &RE,
        r"^([+-])?P(?:(\d+)W)?(?:(\d+)D)?(?:T(?:(\d+)H)?(?:(\d+)M)?(?:(\d+)S)?)?$",
    ) else {
        return 0;
    };
    let Some(caps) = re.captures(d) else {
        return 0;
    };
    let num = |i: usize| -> i64 {
        caps.get(i)
            .and_then(|m| m.as_str().parse::<i64>().ok())
            .unwrap_or(0)
    };
    let v = num(2) * 7 * DAY + num(3) * DAY + num(4) * 3_600_000 + num(5) * 60_000 + num(6) * 1000;
    if caps.get(1).map(|m| m.as_str()) == Some("-") {
        -v
    } else {
        v
    }
}

// ---- recurrence rules ----

fn add_days(d: NaiveDateTime, n: i64) -> NaiveDateTime {
    d + Duration::days(n)
}

fn weekday_sun(d: NaiveDateTime) -> i64 {
    d.weekday().num_days_from_sunday() as i64
}

fn with_date(base: NaiveDateTime, y: i32, mo: i64, day: i64) -> Option<NaiveDateTime> {
    let y2 = y as i64 + mo.div_euclid(12);
    let m2 = mo.rem_euclid(12) + 1;
    let date =
        NaiveDate::from_ymd_opt(i32::try_from(y2).ok()?, m2 as u32, u32::try_from(day).ok()?)?;
    Some(date.and_time(base.time()))
}

fn days_in_month(y: i32, mo: i64) -> i64 {
    let y2 = y as i64 + mo.div_euclid(12);
    let m2 = mo.rem_euclid(12) + 1;
    let (ny, nm) = if m2 == 12 { (y2 + 1, 1) } else { (y2, m2 + 1) };
    let date = i32::try_from(ny)
        .ok()
        .and_then(|ny| NaiveDate::from_ymd_opt(ny, nm as u32, 1))
        .and_then(|d| d.pred_opt());
    date.map(|d| d.day() as i64).unwrap_or(30)
}

fn nth_weekday(base: NaiveDateTime, y: i32, mo: i64, wd: i64, n: i64) -> Option<NaiveDateTime> {
    if n > 0 {
        let first = weekday_sun(with_date(base, y, mo, 1)?);
        with_date(base, y, mo, 1 + ((wd - first + 7) % 7) + (n - 1) * 7)
    } else {
        let last_day = days_in_month(y, mo);
        let last_wd = weekday_sun(with_date(base, y, mo, last_day)?);
        with_date(
            base,
            y,
            mo,
            last_day - ((last_wd - wd + 7) % 7) + (n + 1) * 7,
        )
    }
}

fn parse_rrule(s: &str) -> HashMap<String, String> {
    let mut r = HashMap::new();
    for part in s.split(';') {
        if let Some((k, v)) = part.split_once('=') {
            if !k.is_empty() && !v.is_empty() {
                r.insert(k.to_uppercase(), v.to_owned());
            }
        }
    }
    r
}

fn parse_byday(x: &str) -> Option<(i64, i64)> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = regex(&RE, r"^([+-]?\d+)?(SU|MO|TU|WE|TH|FR|SA)$")?;
    let caps = re.captures(x.trim())?;
    let wd = match caps.get(2)?.as_str() {
        "SU" => 0,
        "MO" => 1,
        "TU" => 2,
        "WE" => 3,
        "TH" => 4,
        "FR" => 5,
        "SA" => 6,
        _ => return None,
    };
    let n = caps
        .get(1)
        .and_then(|m| m.as_str().parse::<i64>().ok())
        .unwrap_or(0);
    Some((n, wd))
}

fn expand(start: NaiveDateTime, rule: &str, until_wall: NaiveDateTime) -> Vec<NaiveDateTime> {
    let r = parse_rrule(rule);
    let freq = r.get("FREQ").map(String::as_str).unwrap_or("");
    let interval = r
        .get("INTERVAL")
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(1)
        .max(1);
    let count = r
        .get("COUNT")
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(i64::MAX);
    let mut until = until_wall;
    if let Some(u) = r.get("UNTIL") {
        if let Some(w) = wall_from_value(u) {
            if w.wall < until {
                until = if w.utc {
                    w.wall
                } else {
                    add_days(w.wall, if w.all_day { 1 } else { 0 })
                };
            }
        }
    }
    let byday: Vec<(i64, i64)> = r
        .get("BYDAY")
        .map(|s| s.split(',').filter_map(parse_byday).collect())
        .unwrap_or_default();
    let bymd: Vec<i64> = r
        .get("BYMONTHDAY")
        .map(|s| {
            s.split(',')
                .filter_map(|x| x.trim().parse::<i64>().ok())
                .collect()
        })
        .unwrap_or_default();
    let mut out = Vec::new();
    let mut n: i64 = 0;
    for step in 0..3000i64 {
        if n >= count {
            break;
        }
        let mut cands: Vec<NaiveDateTime> = Vec::new();
        match freq {
            "DAILY" => cands.push(add_days(start, step * interval)),
            "WEEKLY" => {
                // RRULE weeks start on Monday (RFC 5545 default).
                let week_start =
                    add_days(start, -((weekday_sun(start) + 6) % 7) + step * 7 * interval);
                let days: Vec<i64> = if byday.is_empty() {
                    vec![weekday_sun(start)]
                } else {
                    byday.iter().map(|b| b.1).collect()
                };
                let mut v: Vec<NaiveDateTime> = days
                    .iter()
                    .map(|wd| add_days(week_start, (wd + 6) % 7))
                    .collect();
                v.sort();
                cands = v;
            }
            "MONTHLY" => {
                let y = start.year();
                let mo = start.month0() as i64 + step * interval;
                if !byday.is_empty() {
                    cands = byday
                        .iter()
                        .filter_map(|b| {
                            nth_weekday(start, y, mo, b.1, if b.0 == 0 { 1 } else { b.0 })
                        })
                        .collect();
                } else if !bymd.is_empty() {
                    cands = bymd
                        .iter()
                        .filter_map(|d| {
                            if *d > 0 {
                                with_date(start, y, mo, *d)
                            } else {
                                with_date(start, y, mo, days_in_month(y, mo) + d + 1)
                            }
                        })
                        .collect();
                } else {
                    cands = with_date(start, y, mo, start.day() as i64)
                        .into_iter()
                        .collect();
                }
                cands.sort();
            }
            "YEARLY" => {
                if let Some(d) = with_date(
                    start,
                    start.year() + (step * interval) as i32,
                    start.month0() as i64,
                    start.day() as i64,
                ) {
                    cands.push(d);
                }
            }
            _ => break,
        }
        let mut past = false;
        for c in &cands {
            if *c < start || *c > until || n >= count {
                if *c > until {
                    past = true;
                }
                continue;
            }
            out.push(*c);
            n += 1;
        }
        if past {
            break;
        }
        if let Some(first) = cands.first() {
            if *first > until {
                break;
            }
        }
    }
    out
}

// ---- events ----

struct LinkRegexes {
    meet: Option<Regex>,
    zoom: Option<Regex>,
    teams: Option<Regex>,
}

fn link_regexes() -> &'static LinkRegexes {
    static CELL: OnceLock<LinkRegexes> = OnceLock::new();
    CELL.get_or_init(|| LinkRegexes {
        meet: Regex::new(r"(?i)https://meet\.google\.com/[a-z0-9-]+").ok(),
        zoom: Regex::new(r"(?i)https://[A-Za-z0-9_.-]*zoom\.us/j/\S+").ok(),
        teams: Regex::new(r"(?i)https://teams\.microsoft\.com/\S+").ok(),
    })
}

fn find_link(text: &str) -> String {
    let r = link_regexes();
    let found = [&r.meet, &r.zoom, &r.teams]
        .into_iter()
        .flatten()
        .find_map(|re| re.find(text).map(|m| m.as_str().to_owned()));
    match found {
        Some(s) => s.trim_end_matches(['>', ')', ']']).to_owned(),
        None => String::new(),
    }
}

#[allow(clippy::too_many_arguments)]
fn push_event(
    out: &mut Vec<Event>,
    e: &RawEvent,
    start_ms: i64,
    all_day: bool,
    len: i64,
    from_ms: i64,
    to_ms: i64,
    me: &[String],
) {
    if e.status == "CANCELLED" {
        return;
    }
    let end_ms = start_ms + len;
    if end_ms < from_ms || start_ms > to_ms {
        return;
    }
    let text = format!("{} {} {}", e.conference, e.description, e.location);
    let attendees: Vec<Person> = e
        .attendees
        .iter()
        .filter(|a| !me.contains(&a.email.to_lowercase()))
        .take(50)
        .cloned()
        .collect();
    out.push(Event {
        id: format!(
            "{}|{}",
            if e.uid.is_empty() { "sans-id" } else { &e.uid },
            iso(start_ms)
        ),
        title: if e.title.is_empty() {
            "(Sans titre)".to_owned()
        } else {
            e.title.clone()
        },
        start: iso(start_ms),
        end: iso(end_ms),
        all_day,
        location: e.location.clone(),
        description: e.description.chars().take(2000).collect(),
        organizer: e.organizer.clone(),
        attendees,
        link: find_link(&text),
        start_ms,
        end_ms,
    });
}

pub fn build_events(raw: &[RawEvent], from_ms: i64, to_ms: i64, me: &[String]) -> Vec<Event> {
    let mut override_index: HashMap<String, usize> = HashMap::new();
    let mut override_order: Vec<String> = Vec::new();
    for (i, e) in raw.iter().enumerate() {
        if e.uid.is_empty() {
            continue;
        }
        let Some(rid) = &e.recurrence_id else {
            continue;
        };
        if let Some((ms, _)) = prop_to_ms(rid, DEFAULT_TZ) {
            let key = format!("{}|{}", e.uid, ms);
            match override_index.get_mut(&key) {
                Some(slot) => *slot = i,
                None => {
                    override_index.insert(key.clone(), i);
                    override_order.push(key);
                }
            }
        }
    }

    let mut out = Vec::new();
    for e in raw {
        if e.recurrence_id.is_some() {
            continue;
        }
        let Some(dtstart) = &e.dtstart else {
            continue;
        };
        let Some((s_ms, s_all_day)) = prop_to_ms(dtstart, DEFAULT_TZ) else {
            continue;
        };
        let mut len: i64 = 0;
        if let Some(dtend) = &e.dtend {
            if let Some((en, _)) = prop_to_ms(dtend, DEFAULT_TZ) {
                len = en - s_ms;
            }
        } else if !e.duration.is_empty() {
            len = duration_ms(&e.duration);
        } else if s_all_day {
            len = DAY;
        }

        if e.rrule.is_empty() {
            push_event(&mut out, e, s_ms, s_all_day, len, from_ms, to_ms, me);
            continue;
        }

        let tz = if s_all_day {
            DEFAULT_TZ
        } else {
            valid_tz(
                dtstart
                    .params
                    .get("TZID")
                    .map(String::as_str)
                    .unwrap_or("Europe/Paris"),
            )
        };
        let Some(w) = wall_from_value(&dtstart.value) else {
            continue;
        };
        let start_wall = if w.utc {
            chrono::DateTime::from_timestamp_millis(s_ms + tz_offset_ms(s_ms, tz))
                .map(|d| d.naive_utc())
        } else {
            Some(w.wall)
        };
        let Some(start_wall) = start_wall else {
            continue;
        };
        let until_wall =
            chrono::DateTime::from_timestamp_millis(to_ms + tz_offset_ms(to_ms, tz) + DAY)
                .map(|d| d.naive_utc())
                .unwrap_or(w.wall);

        let mut ex: HashSet<i64> = HashSet::new();
        for x in &e.exdates {
            for v in x.value.split(',') {
                let prop = Line {
                    name: "EXDATE".to_owned(),
                    params: x.params.clone(),
                    value: v.to_owned(),
                };
                if let Some((ms, _)) = prop_to_ms(&prop, tz) {
                    ex.insert(ms);
                }
            }
        }

        for wall in expand(start_wall, &e.rrule, until_wall) {
            let ms = if s_all_day {
                wall_to_ms(wall, DEFAULT_TZ)
            } else {
                wall_to_ms(wall, tz)
            };
            if ex.contains(&ms) {
                continue;
            }
            if override_index.contains_key(&format!("{}|{}", e.uid, ms)) {
                continue;
            }
            push_event(&mut out, e, ms, s_all_day, len, from_ms, to_ms, me);
        }
    }

    for key in &override_order {
        let Some(&idx) = override_index.get(key) else {
            continue;
        };
        let ov = &raw[idx];
        let Some(dtstart) = &ov.dtstart else {
            continue;
        };
        let Some((s_ms, s_all_day)) = prop_to_ms(dtstart, DEFAULT_TZ) else {
            continue;
        };
        let mut len: i64 = 0;
        if let Some(dtend) = &ov.dtend {
            if let Some((en, _)) = prop_to_ms(dtend, DEFAULT_TZ) {
                len = en - s_ms;
            }
        }
        push_event(&mut out, ov, s_ms, s_all_day, len, from_ms, to_ms, me);
    }

    out.sort_by(|a, b| a.start.cmp(&b.start));
    out
}

// ---- network ----

async fn download(url: &str) -> Result<String, String> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(FETCH_TIMEOUT_SECS))
        .build()
        .map_err(|e| e.to_string())?;
    let res = client
        .get(url)
        .header("User-Agent", "Jarvis")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let status = res.status();
    if !status.is_success() {
        return Err(if status.as_u16() == 404 {
            "Adresse iCal introuvable (lien périmé ?)".to_owned()
        } else {
            format!("L'agenda a répondu {}", status.as_u16())
        });
    }
    let text = res.text().await.map_err(|e| e.to_string())?;
    if !text.contains("BEGIN:VCALENDAR") {
        return Err("Ce lien ne renvoie pas un agenda au format iCal.".to_owned());
    }
    Ok(text)
}

fn window_now() -> (i64, i64) {
    let now = now_ms();
    (now - DAY, now + 15 * DAY)
}

// ---- agenda.json and cache ----

struct Inner {
    data_dir: PathBuf,
    cache: Mutex<Cache>,
    loading: AtomicBool,
}

/// Shared agenda state; clone to share between handlers.
#[derive(Clone)]
pub struct Agenda {
    inner: Arc<Inner>,
}

impl Agenda {
    pub fn new(data_dir: impl Into<PathBuf>) -> Self {
        Self {
            inner: Arc::new(Inner {
                data_dir: data_dir.into(),
                cache: Mutex::new(Cache::default()),
                loading: AtomicBool::new(false),
            }),
        }
    }

    fn file(&self) -> PathBuf {
        self.inner.data_dir.join("agenda.json")
    }

    fn read_config(&self) -> Value {
        fs::read_to_string(self.file())
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .unwrap_or(Value::Null)
    }

    /// The secret iCal URL; never put it in a response.
    pub fn get_url(&self) -> String {
        match self.read_config().get("icalUrl") {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Number(n)) => {
                if n.as_f64() == Some(0.0) {
                    String::new()
                } else {
                    n.to_string()
                }
            }
            _ => String::new(),
        }
    }

    pub fn save_url(&self, url: &str) -> io::Result<()> {
        let file = self.file();
        if let Some(parent) = file.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let body = serde_json::json!({ "icalUrl": url });
        let text = serde_json::to_string_pretty(&body).map_err(io::Error::other)?;
        fs::write(&file, text)?;
        self.clear_cache();
        Ok(())
    }

    pub fn clear_url(&self) {
        let _ = fs::remove_file(self.file());
        self.clear_cache();
    }

    fn clear_cache(&self) {
        if let Ok(mut cache) = self.inner.cache.lock() {
            *cache = Cache::default();
        }
    }

    fn snapshot(&self) -> Cache {
        self.inner
            .cache
            .lock()
            .map(|c| c.clone())
            .unwrap_or_default()
    }

    fn store(&self, cache: Cache) {
        if let Ok(mut slot) = self.inner.cache.lock() {
            *slot = cache;
        }
    }

    fn view_of(cache: &Cache, configured: bool) -> AgendaView {
        AgendaView {
            configured,
            error: cache.error.clone(),
            updated_at: cache.updated_at,
            events: cache.events.clone(),
            me: cache.me.clone(),
        }
    }

    /// Current cache, read without any network call.
    pub fn get_view(&self) -> AgendaView {
        let cache = self.snapshot();
        Self::view_of(&cache, !self.get_url().is_empty())
    }

    /// Fetches the feed when missing or stale (or forced), then returns the view.
    pub async fn refresh(&self, force: bool) -> AgendaView {
        let url = self.get_url();
        if url.is_empty() {
            self.clear_cache();
            return self.get_view();
        }
        if !force && now_ms() - self.snapshot().updated_at < REFRESH_MS {
            return self.get_view();
        }
        // One refresh at a time; other callers get the current cache, like the shared promise in agenda.js.
        if self.inner.loading.swap(true, Ordering::SeqCst) {
            return self.get_view();
        }
        let result = self.load(&url).await;
        self.inner.loading.store(false, Ordering::SeqCst);
        match result {
            Ok((events, me)) => self.store(Cache {
                events,
                updated_at: now_ms(),
                error: String::new(),
                me,
            }),
            Err(message) => {
                let old = self.snapshot();
                self.store(Cache {
                    events: old.events,
                    updated_at: now_ms(),
                    error: message,
                    me: old.me,
                });
            }
        }
        self.get_view()
    }

    async fn load(&self, url: &str) -> Result<(Vec<Event>, Vec<String>), String> {
        let (from, to) = window_now();
        let text = download(url).await?;
        let me = owner_emails(&text, url);
        let events = build_events(&parse_ics(&text), from, to, &me);
        Ok((events, me))
    }

    /// Checks a link before saving it; returns the number of events in the window.
    pub async fn test_url(&self, url: &str) -> Result<usize, String> {
        let (from, to) = window_now();
        let text = download(url).await?;
        Ok(build_events(&parse_ics(&text), from, to, &[]).len())
    }

    /// Event starting within the minute (or started in the last 5 minutes).
    pub fn starting_now(&self) -> Option<Event> {
        let now = now_ms();
        self.snapshot()
            .events
            .into_iter()
            .find(|e| !e.all_day && now >= e.start_ms - 60_000 && now <= e.start_ms + 5 * 60_000)
    }

    pub fn summary_for_prompt(&self) -> String {
        let now = now_ms();
        let end = now + 7 * DAY;
        let cache = self.snapshot();
        let list: Vec<&Event> = cache
            .events
            .iter()
            .filter(|e| e.end_ms >= now - 3_600_000 && e.start_ms <= end)
            .take(40)
            .collect();
        if list.is_empty() {
            return if cache.updated_at != 0 {
                "Aucun rendez-vous dans les 7 prochains jours.".to_owned()
            } else {
                String::new()
            };
        }
        list.iter()
            .map(|e| {
                let s = paris_time(e.start_ms);
                let en = paris_time(e.end_ms);
                let who = e
                    .attendees
                    .iter()
                    .map(|a| {
                        if a.name.is_empty() {
                            a.email.clone()
                        } else {
                            a.name.clone()
                        }
                    })
                    .filter(|x| !x.is_empty())
                    .take(6)
                    .collect::<Vec<_>>()
                    .join(", ");
                let mut line = String::from("- ");
                match s {
                    Some(s) => line.push_str(&day_label(s)),
                    None => line.push_str(&e.start),
                }
                if e.all_day {
                    line.push_str(" (toute la journée)");
                } else if let (Some(s), Some(en)) = (s, en) {
                    line.push_str(&format!(" de {} à {}", time_label(s), time_label(en)));
                }
                line.push_str(" : ");
                line.push_str(&e.title);
                if !who.is_empty() {
                    line.push_str(&format!(" (avec {who})"));
                }
                if !e.location.is_empty() {
                    let loc: String = e.location.chars().take(80).collect();
                    line.push_str(&format!(" [lieu : {loc}]"));
                }
                line
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[cfg(test)]
    fn store_for_test(&self, events: Vec<Event>, updated_at: i64) {
        self.store(Cache {
            events,
            updated_at,
            error: String::new(),
            me: Vec::new(),
        });
    }
}

fn paris_time(ms: i64) -> Option<NaiveDateTime> {
    let dt = chrono::DateTime::from_timestamp_millis(ms)?;
    Some(dt.with_timezone(&DEFAULT_TZ).naive_local())
}

fn day_label(dt: NaiveDateTime) -> String {
    const WEEKDAYS: [&str; 7] = [
        "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche",
    ];
    const MONTHS: [&str; 12] = [
        "janvier",
        "février",
        "mars",
        "avril",
        "mai",
        "juin",
        "juillet",
        "août",
        "septembre",
        "octobre",
        "novembre",
        "décembre",
    ];
    let wd = dt.weekday().num_days_from_monday() as usize;
    let mo = dt.month0() as usize;
    format!(
        "{} {} {}",
        WEEKDAYS[wd.min(6)],
        dt.day(),
        MONTHS[mo.min(11)]
    )
}

fn time_label(dt: NaiveDateTime) -> String {
    format!("{:02}:{:02}", dt.hour(), dt.minute())
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWNER_ICS: &str = "BEGIN:VCALENDAR\r\nX-WR-CALNAME:Moi.Meme@example.com\r\nBEGIN:VEVENT\r\nUID:1\r\nSUMMARY:Point projet\r\nDTSTART:20261216T090000Z\r\nDTEND:20261216T100000Z\r\nATTENDEE;CN=moi.meme@example.com:mailto:moi.meme@example.com\r\nATTENDEE;CN=Alice Martin:mailto:alice@example.com\r\nATTENDEE;CN=Bob:mailto:bob@example.com\r\nEND:VEVENT\r\nEND:VCALENDAR";

    #[test]
    fn owner_emails_matches_calendar_name_and_url() {
        assert_eq!(
            owner_emails(OWNER_ICS, "https://example.com/cal.ics"),
            vec!["moi.meme@example.com"]
        );
        let renamed =
            OWNER_ICS.replace("X-WR-CALNAME:Moi.Meme@example.com", "X-WR-CALNAME:Travail");
        let url = "https://calendar.google.com/calendar/ical/moi.meme%40example.com/private-abc123/basic.ics";
        assert_eq!(owner_emails(&renamed, url), vec!["moi.meme@example.com"]);
        assert!(owner_emails(&renamed, "https://example.com/cal.ics").is_empty());
    }

    #[test]
    fn owner_is_left_out_of_attendees() {
        let from = 1_797_000_000_000; // 2026-12-11
        let to = from + 30 * DAY;
        let raw = parse_ics(OWNER_ICS);
        let me = owner_emails(OWNER_ICS, "");
        let events = build_events(&raw, from, to, &me);
        assert_eq!(events.len(), 1);
        let emails: Vec<&str> = events[0]
            .attendees
            .iter()
            .map(|a| a.email.as_str())
            .collect();
        assert_eq!(emails, vec!["alice@example.com", "bob@example.com"]);
        assert_eq!(events[0].attendees[0].name, "Alice Martin");
        let all = build_events(&raw, from, to, &[]);
        assert_eq!(all[0].attendees.len(), 3);
    }

    #[test]
    fn parses_folded_escaped_and_meeting_link() {
        let ics = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:abc\r\nSUMMARY:Réunion\\, budget\r\n , suite\r\nDESCRIPTION:Ligne 1\\nLigne 2\r\nLOCATION:Salle A\\; ici\r\nX-GOOGLE-CONFERENCE:https://meet.google.com/abc-defg-hij\r\nDTSTART;TZID=Europe/Paris:20261216T090000\r\nDTEND;TZID=Europe/Paris:20261216T100000\r\nORGANIZER;CN=Chef:mailto:chef@example.com\r\nEND:VEVENT\r\nEND:VCALENDAR";
        let raw = parse_ics(ics);
        assert_eq!(raw.len(), 1);
        assert_eq!(raw[0].title, "Réunion, budget, suite");
        assert_eq!(raw[0].description, "Ligne 1\nLigne 2");
        assert_eq!(raw[0].location, "Salle A; ici");
        let organizer = raw[0].organizer.clone().unwrap();
        assert_eq!(organizer.name, "Chef");
        assert_eq!(organizer.email, "chef@example.com");
        let events = build_events(&raw, 0, 4_000_000_000_000, &[]);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].link, "https://meet.google.com/abc-defg-hij");
        // 09:00 Paris in December is 08:00 UTC.
        assert_eq!(events[0].start, "2026-12-16T08:00:00.000Z");
        assert_eq!(events[0].end, "2026-12-16T09:00:00.000Z");
        assert_eq!(events[0].id, "abc|2026-12-16T08:00:00.000Z");
    }

    #[test]
    fn expands_recurrence_with_exdate_and_override() {
        let ics = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:daily\r\nSUMMARY:Point\r\nDTSTART:20261216T090000Z\r\nDURATION:PT30M\r\nRRULE:FREQ=DAILY;COUNT=3\r\nEXDATE:20261217T090000Z\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:daily\r\nRECURRENCE-ID:20261218T090000Z\r\nSUMMARY:Point décalé\r\nDTSTART:20261218T110000Z\r\nDTEND:20261218T113000Z\r\nEND:VEVENT\r\nEND:VCALENDAR";
        let from = 1_797_000_000_000i64;
        let raw = parse_ics(ics);
        let events = build_events(&raw, from, from + 10 * DAY, &[]);
        let starts: Vec<&str> = events.iter().map(|e| e.start.as_str()).collect();
        assert_eq!(
            starts,
            vec!["2026-12-16T09:00:00.000Z", "2026-12-18T11:00:00.000Z"]
        );
        assert_eq!(events[0].end, "2026-12-16T09:30:00.000Z");
        assert_eq!(events[1].title, "Point décalé");
    }

    #[test]
    fn skips_cancelled_and_out_of_window() {
        let base = 1_797_000_000_000i64;
        let ics = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:a\r\nSUMMARY:Annulé\r\nSTATUS:CANCELLED\r\nDTSTART:20261216T090000Z\r\nDTEND:20261216T100000Z\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:b\r\nSUMMARY:Loin\r\nDTSTART:20270116T090000Z\r\nDTEND:20270116T100000Z\r\nEND:VEVENT\r\nEND:VCALENDAR";
        let raw = parse_ics(ics);
        let events = build_events(&raw, base, base + 3 * DAY, &[]);
        assert!(events.is_empty());
    }

    #[test]
    fn url_is_stored_and_never_part_of_the_view() {
        let dir = tempfile::tempdir().unwrap();
        let agenda = Agenda::new(dir.path());
        assert_eq!(agenda.get_url(), "");
        assert!(!agenda.get_view().configured);

        agenda.save_url("https://x.test/SECRET").unwrap();
        assert_eq!(agenda.get_url(), "https://x.test/SECRET");
        let file = fs::read_to_string(dir.path().join("agenda.json")).unwrap();
        assert_eq!(file, "{\n  \"icalUrl\": \"https://x.test/SECRET\"\n}");
        let view = agenda.get_view();
        assert!(view.configured);
        let json = serde_json::to_string(&view).unwrap();
        assert!(!json.contains("SECRET"));

        agenda.clear_url();
        assert_eq!(agenda.get_url(), "");
        assert!(!dir.path().join("agenda.json").exists());
        assert!(!agenda.get_view().configured);
    }

    #[test]
    fn summary_for_prompt_formats_events_in_paris_time() {
        let dir = tempfile::tempdir().unwrap();
        let agenda = Agenda::new(dir.path());
        assert_eq!(agenda.summary_for_prompt(), "");
        agenda.store_for_test(Vec::new(), 123);
        assert_eq!(
            agenda.summary_for_prompt(),
            "Aucun rendez-vous dans les 7 prochains jours."
        );

        let now = now_ms();
        let start = now + 2 * DAY;
        let events = vec![Event {
            id: "u|s".to_owned(),
            title: "Déjeuner".to_owned(),
            start: iso(start),
            end: iso(start + 3_600_000),
            all_day: false,
            location: "Chez Paul".to_owned(),
            description: String::new(),
            organizer: None,
            attendees: vec![Person {
                name: "Alice".to_owned(),
                email: "alice@example.com".to_owned(),
            }],
            link: String::new(),
            start_ms: start,
            end_ms: start + 3_600_000,
        }];
        agenda.store_for_test(events, now);
        let summary = agenda.summary_for_prompt();
        assert!(summary.starts_with("- "), "{summary}");
        assert!(summary.contains(" de "));
        assert!(summary.contains(" : Déjeuner (avec Alice) [lieu : Chez Paul]"));
    }

    #[test]
    fn starting_now_picks_an_ongoing_start() {
        let dir = tempfile::tempdir().unwrap();
        let agenda = Agenda::new(dir.path());
        let now = now_ms();
        let event = Event {
            id: "u|s".to_owned(),
            title: "Rdv".to_owned(),
            start: iso(now - 30_000),
            end: iso(now + 600_000),
            all_day: false,
            location: String::new(),
            description: String::new(),
            organizer: None,
            attendees: Vec::new(),
            link: String::new(),
            start_ms: now - 30_000,
            end_ms: now + 600_000,
        };
        agenda.store_for_test(vec![event], now);
        assert_eq!(
            agenda.starting_now().map(|e| e.title),
            Some("Rdv".to_owned())
        );
    }

    #[test]
    fn parses_line_parameters_and_quotes() {
        let lines = parse_lines(
            "ATTENDEE;CN=\"Doe, John\";ROLE=REQ-PARTICIPANT:mailto:john@example.com\r\n",
        );
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].name, "ATTENDEE");
        assert_eq!(
            lines[0].params.get("CN").map(String::as_str),
            Some("Doe, John")
        );
        assert_eq!(
            lines[0].params.get("ROLE").map(String::as_str),
            Some("REQ-PARTICIPANT")
        );
        assert_eq!(lines[0].value, "mailto:john@example.com");
        assert_eq!(duration_ms("PT1H30M"), 5_400_000);
        assert_eq!(duration_ms("-P1D"), -DAY);
        assert_eq!(duration_ms("bad"), 0);
    }
}
