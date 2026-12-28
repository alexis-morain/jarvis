// Agenda: iCal links (Google, Outlook…) and CalDAV accounts (Yahoo, iCloud, Nextcloud…, caldav.rs) kept in
// memory, merged, and summarised for the assistant's prompt. The links and the app passwords are secrets: they
// stay in agenda.json and never go back to the page.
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

/// Shape returned by GET /api/agenda, without the secret URLs.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgendaView {
    pub configured: bool,
    pub error: String,
    pub updated_at: i64,
    pub events: Vec<Event>,
    pub me: Vec<String>,
    pub calendars: Vec<CalendarView>,
}

/// One linked calendar as the page sees it: its host only, never the link.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarView {
    pub id: String,
    pub name: String,
    pub host: String,
    pub error: String,
    pub count: usize,
    pub updated_at: i64,
}

/// One entry of agenda.json: a secret link, or a CalDAV account when it has a login (`url` is then its server).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Calendar {
    id: String,
    name: String,
    url: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    user: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    password: String,
}

#[derive(Clone, Debug, Default)]
struct Feed {
    events: Vec<Event>,
    me: Vec<String>,
    error: String,
    updated_at: i64,
}

#[derive(Clone, Debug, Default)]
struct Cache {
    feeds: HashMap<String, Feed>,
    updated_at: i64,
}

const MAX_CALENDARS: usize = 10;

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
        regex(&MAIL, r"^[^\s@/]+@[^\s@/]+\.[^\s@/]+$").is_some_and(|re| re.is_match(s))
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

/// The zone a calendar names: an IANA name, or the name Windows gives it (Outlook and Exchange
/// write "Pacific Standard Time"). Anything else is read as Paris time.
fn valid_tz(name: &str) -> Tz {
    let name = name.trim().trim_matches('"');
    Tz::from_str(name)
        .ok()
        .or_else(|| crate::windows_zones::iana(name).and_then(|iana| Tz::from_str(iana).ok()))
        .unwrap_or(DEFAULT_TZ)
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
    // A date without time has no zone: it is that day for whoever reads it, whatever TZID the
    // calendar adds (read in that zone, the day would start the evening before, or the next morning).
    let tz = match prop.params.get("TZID") {
        Some(name) if !w.all_day => valid_tz(name),
        _ => fallback,
    };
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

// reqwest's errors quote the URL, which is a secret: the page only gets a fixed sentence.
fn fetch_error(e: &reqwest::Error) -> String {
    if e.is_timeout() {
        "L'agenda ne répond pas.".to_owned()
    } else {
        "Impossible de joindre l'agenda.".to_owned()
    }
}

async fn download(url: &str) -> Result<String, String> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(FETCH_TIMEOUT_SECS))
        .build()
        .map_err(|e| fetch_error(&e))?;
    let res = client
        .get(url)
        .header("User-Agent", "Nemos")
        .send()
        .await
        .map_err(|e| fetch_error(&e))?;
    let status = res.status();
    if !status.is_success() {
        return Err(if status.as_u16() == 404 {
            "Adresse iCal introuvable (lien périmé ?)".to_owned()
        } else {
            format!("L'agenda a répondu {}", status.as_u16())
        });
    }
    let text = res.text().await.map_err(|e| fetch_error(&e))?;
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

/// Turns a pasted link into the https address to fetch, or says why it cannot be used.
pub fn normalize_url(link: &str) -> Result<String, String> {
    let mut clean = link.trim().to_owned();
    let starts = |s: &str, with: &str| {
        s.get(..with.len())
            .is_some_and(|p| p.eq_ignore_ascii_case(with))
    };
    if starts(&clean, "webcal://") {
        clean = format!("https://{}", &clean[9..]);
    }
    let valid = clean.len() <= 2000
        && starts(&clean, "https://")
        && !clean.chars().any(char::is_whitespace);
    if valid {
        Ok(clean)
    } else {
        Err("Colle l'adresse complète, elle commence par https://".to_owned())
    }
}

fn host_of(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_owned))
        .unwrap_or_default()
}

/// Name given to a calendar added without one, from where it comes.
pub fn default_name(url: &str) -> String {
    let host = host_of(url).to_lowercase();
    if host == "calendar.google.com" {
        "Google Agenda".to_owned()
    } else if host == "yahoo.com" || host.ends_with(".yahoo.com") {
        "Yahoo Agenda".to_owned()
    } else if host.starts_with("outlook.") {
        "Outlook".to_owned()
    } else if host == "icloud.com" || host.ends_with(".icloud.com") {
        "iCloud".to_owned()
    } else if url.contains("/remote.php/dav/") {
        "Nextcloud".to_owned()
    } else if host.is_empty() {
        "Agenda".to_owned()
    } else {
        host
    }
}

fn id_of(url: &str) -> String {
    use sha2::Digest;
    let hash = sha2::Sha256::digest(url.as_bytes());
    hash.iter().take(5).map(|b| format!("{b:02x}")).collect()
}

fn new_id(taken: &[Calendar]) -> String {
    loop {
        let mut buf = [0u8; 5];
        let _ = getrandom::getrandom(&mut buf);
        let id: String = buf.iter().map(|b| format!("{b:02x}")).collect();
        if !taken.iter().any(|c| c.id == id) {
            return id;
        }
    }
}

/// Merges the events of several calendars: an event in two of them (same UID and start) shows once,
/// and the owners of every calendar are left out of the guests.
pub fn merge_events(lists: &[&[Event]], me: &[String]) -> Vec<Event> {
    let mut seen: HashSet<&str> = HashSet::new();
    let mut out = Vec::new();
    for list in lists {
        for e in list.iter() {
            if !seen.insert(e.id.as_str()) {
                continue;
            }
            let mut e = e.clone();
            e.attendees
                .retain(|a| !me.contains(&a.email.to_lowercase()));
            out.push(e);
        }
    }
    out.sort_by(|a, b| a.start.cmp(&b.start));
    out
}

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

    /// The linked calendars, with their secret links. A file from an older version holds a single
    /// `icalUrl`: it is read as one calendar whose id comes from the link, so it stays the same
    /// until the list is written again.
    fn calendars(&self) -> Vec<Calendar> {
        let config = fs::read_to_string(self.file())
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .unwrap_or(Value::Null);
        if let Some(list) = config.get("calendars").and_then(Value::as_array) {
            return list
                .iter()
                .filter_map(|v| serde_json::from_value::<Calendar>(v.clone()).ok())
                .filter(|c| !c.url.is_empty() && !c.id.is_empty())
                .collect();
        }
        match config.get("icalUrl") {
            Some(Value::String(url)) if !url.is_empty() => vec![Calendar {
                id: id_of(url),
                name: default_name(url),
                url: url.clone(),
                ..Calendar::default()
            }],
            _ => Vec::new(),
        }
    }

    fn write(&self, list: &[Calendar]) -> io::Result<()> {
        let file = self.file();
        if list.is_empty() {
            return match fs::remove_file(&file) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            };
        }
        if let Some(parent) = file.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        // `icalUrl` keeps the first link for an older Nemos reinstalled over this one.
        let link = list.iter().find(|c| c.user.is_empty()).map(|c| &c.url);
        let body = serde_json::json!({ "calendars": list, "icalUrl": link });
        let text = serde_json::to_string_pretty(&body).map_err(io::Error::other)?;
        fs::write(&file, text)
    }

    /// Adds a calendar whose link was already checked (`test_url`).
    pub fn add(&self, name: &str, url: &str) -> Result<CalendarView, String> {
        self.add_entry(name, url, "", "")
    }

    /// Adds a CalDAV account: all its calendars, read with its app password.
    pub fn add_account(
        &self,
        name: &str,
        url: &str,
        user: &str,
        password: &str,
    ) -> Result<CalendarView, String> {
        let (user, password) = (user.trim(), password.trim());
        if user.is_empty() || password.is_empty() {
            return Err("Écris ton identifiant et ton mot de passe d'application.".to_owned());
        }
        if user.len() > 300 || password.len() > 300 {
            return Err(crate::caldav::REFUSED.to_owned());
        }
        self.add_entry(name, url, user, password)
    }

    fn add_entry(
        &self,
        name: &str,
        url: &str,
        user: &str,
        password: &str,
    ) -> Result<CalendarView, String> {
        let mut list = self.calendars();
        if list.iter().any(|c| c.url == url && c.user == user) {
            return Err("Cet agenda est déjà relié.".to_owned());
        }
        if list.len() >= MAX_CALENDARS {
            return Err("Dix agendas au plus.".to_owned());
        }
        let name: String = name
            .trim()
            .replace(['\r', '\n'], " ")
            .chars()
            .take(60)
            .collect();
        let calendar = Calendar {
            id: new_id(&list),
            name: if name.is_empty() {
                default_name(url)
            } else {
                name
            },
            url: url.to_owned(),
            user: user.to_owned(),
            password: password.to_owned(),
        };
        list.push(calendar.clone());
        self.write(&list)
            .map_err(|_| "Impossible d'enregistrer l'agenda.".to_owned())?;
        Ok(Self::calendar_view(&calendar, None))
    }

    pub fn remove(&self, id: &str) -> bool {
        let mut list = self.calendars();
        let before = list.len();
        list.retain(|c| c.id != id);
        if list.len() == before || self.write(&list).is_err() {
            return false;
        }
        if let Ok(mut cache) = self.inner.cache.lock() {
            cache.feeds.remove(id);
        }
        true
    }

    pub fn clear(&self) {
        let _ = self.write(&[]);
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

    fn calendar_view(c: &Calendar, feed: Option<&Feed>) -> CalendarView {
        CalendarView {
            id: c.id.clone(),
            name: c.name.clone(),
            host: host_of(&c.url),
            error: feed.map(|f| f.error.clone()).unwrap_or_default(),
            count: feed.map_or(0, |f| f.events.len()),
            updated_at: feed.map_or(0, |f| f.updated_at),
        }
    }

    fn view_of(cache: &Cache, list: &[Calendar]) -> AgendaView {
        let feeds: Vec<(&Calendar, &Feed)> = list
            .iter()
            .filter_map(|c| cache.feeds.get(&c.id).map(|f| (c, f)))
            .collect();
        let mut me: Vec<String> = Vec::new();
        for (_, f) in &feeds {
            for m in &f.me {
                if !me.contains(m) {
                    me.push(m.clone());
                }
            }
        }
        let lists: Vec<&[Event]> = feeds.iter().map(|(_, f)| f.events.as_slice()).collect();
        let errors: Vec<String> = feeds
            .iter()
            .filter(|(_, f)| !f.error.is_empty())
            .map(|(c, f)| {
                if list.len() > 1 {
                    format!("{} : {}", c.name, f.error)
                } else {
                    f.error.clone()
                }
            })
            .collect();
        AgendaView {
            configured: !list.is_empty(),
            error: errors.join(" ; "),
            updated_at: cache.updated_at,
            events: merge_events(&lists, &me),
            me,
            calendars: list
                .iter()
                .map(|c| Self::calendar_view(c, cache.feeds.get(&c.id)))
                .collect(),
        }
    }

    /// Current cache, read without any network call.
    pub fn get_view(&self) -> AgendaView {
        Self::view_of(&self.snapshot(), &self.calendars())
    }

    /// Fetches the feeds when missing or stale (or forced), then returns the view.
    pub async fn refresh(&self, force: bool) -> AgendaView {
        let list = self.calendars();
        if list.is_empty() {
            self.clear_cache();
            return self.get_view();
        }
        let cache = self.snapshot();
        let missing = list.iter().any(|c| !cache.feeds.contains_key(&c.id));
        if !force && !missing && now_ms() - cache.updated_at < REFRESH_MS {
            return self.get_view();
        }
        // One refresh at a time; other callers get the current cache, like the shared promise in agenda.js.
        if self.inner.loading.swap(true, Ordering::SeqCst) {
            return self.get_view();
        }
        let mut tasks = tokio::task::JoinSet::new();
        for c in &list {
            let c = c.clone();
            tasks.spawn(async move { (c.id.clone(), Self::load(&c).await) });
        }
        let mut results = Vec::new();
        while let Some(done) = tasks.join_next().await {
            if let Ok(r) = done {
                results.push(r);
            }
        }
        self.inner.loading.store(false, Ordering::SeqCst);
        let now = now_ms();
        if let Ok(mut cache) = self.inner.cache.lock() {
            cache.feeds.retain(|id, _| list.iter().any(|c| &c.id == id));
            for (id, result) in results {
                let feed = match result {
                    Ok((events, me)) => Feed {
                        events,
                        me,
                        error: String::new(),
                        updated_at: now,
                    },
                    Err(message) => {
                        let old = cache.feeds.remove(&id).unwrap_or_default();
                        Feed {
                            error: message,
                            updated_at: now,
                            ..old
                        }
                    }
                };
                cache.feeds.insert(id, feed);
            }
            cache.updated_at = now;
        }
        self.get_view()
    }

    async fn load(c: &Calendar) -> Result<(Vec<Event>, Vec<String>), String> {
        let (from, to) = window_now();
        let url = c.url.as_str();
        if !c.user.is_empty() {
            let account = crate::caldav::Account {
                url: c.url.clone(),
                user: c.user.clone(),
                password: c.password.clone(),
            };
            let found = crate::caldav::read(&account, from, to).await?;
            let lists: Vec<Vec<Event>> = found
                .calendars
                .iter()
                .map(|text| build_events(&parse_ics(text), from, to, &found.me))
                .collect();
            let lists: Vec<&[Event]> = lists.iter().map(Vec::as_slice).collect();
            return Ok((merge_events(&lists, &found.me), found.me));
        }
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

    /// Reads one saved calendar again and updates its part of the cache only, so a test costs one
    /// download, not a refresh of every calendar. The link never leaves this module.
    pub async fn test_calendar(&self, id: &str) -> Result<usize, String> {
        let Some(c) = self.calendars().into_iter().find(|c| c.id == id) else {
            return Err("Agenda introuvable.".to_owned());
        };
        let result = Self::load(&c).await;
        let updated_at = now_ms();
        let Ok(mut cache) = self.inner.cache.lock() else {
            return result.map(|(events, _)| events.len());
        };
        let old = cache.feeds.remove(id).unwrap_or_default();
        let (feed, answer) = match result {
            Ok((events, me)) => {
                let count = events.len();
                let feed = Feed {
                    events,
                    me,
                    error: String::new(),
                    updated_at,
                };
                (feed, Ok(count))
            }
            Err(message) => {
                let feed = Feed {
                    error: message.clone(),
                    updated_at,
                    ..old
                };
                (feed, Err(message))
            }
        };
        cache.feeds.insert(id.to_owned(), feed);
        answer
    }

    /// Event starting within the minute (or started in the last 5 minutes).
    pub fn starting_now(&self) -> Option<Event> {
        self.starting(|_| true)
    }

    /// The same for a meeting only: others are invited, or it has a video link (#757).
    pub fn meeting_now(&self) -> Option<Event> {
        self.starting(|e| !e.link.is_empty() || !e.attendees.is_empty())
    }

    fn starting(&self, keep: impl Fn(&Event) -> bool) -> Option<Event> {
        let now = now_ms();
        self.get_view().events.into_iter().find(|e| {
            !e.all_day && now >= e.start_ms - 60_000 && now <= e.start_ms + 5 * 60_000 && keep(e)
        })
    }

    pub fn summary_for_prompt(&self) -> String {
        let now = now_ms();
        let end = now + 7 * DAY;
        let view = self.get_view();
        let list: Vec<&Event> = view
            .events
            .iter()
            .filter(|e| e.end_ms >= now - 3_600_000 && e.start_ms <= end)
            .take(40)
            .collect();
        if list.is_empty() {
            return if view.updated_at != 0 {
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
        let id = match self.calendars().first() {
            Some(c) => c.id.clone(),
            None => self.add("Test", "https://x.test/a.ics").unwrap().id,
        };
        if let Ok(mut cache) = self.inner.cache.lock() {
            cache.feeds.insert(
                id,
                Feed {
                    events,
                    updated_at,
                    ..Feed::default()
                },
            );
            cache.updated_at = updated_at;
        }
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
    fn owner_emails_reads_an_address_with_any_letter() {
        // the letter "s" was once refused in an address: most owners stayed among their own guests
        let ics = OWNER_ICS.replace("Moi.Meme@example.com", "Alexis.Dupuis@societes.example");
        assert_eq!(
            owner_emails(&ics, "https://example.com/cal.ics"),
            vec!["alexis.dupuis@societes.example"]
        );
        let url = "https://calendar.google.com/calendar/ical/alexis.dupuis%40societes.example/private-abc123/basic.ics";
        let renamed =
            OWNER_ICS.replace("X-WR-CALNAME:Moi.Meme@example.com", "X-WR-CALNAME:Travail");
        assert_eq!(
            owner_emails(&renamed, url),
            vec!["alexis.dupuis@societes.example"]
        );
        // a calendar's name that only looks like an address is not one
        for name in ["Equipe@maison", "Point du lundi @ bureau.fr", "a@b.c d"] {
            let named = OWNER_ICS.replace("Moi.Meme@example.com", name);
            assert!(
                owner_emails(&named, "https://example.com/cal.ics").is_empty(),
                "{name}"
            );
        }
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
    fn reads_the_windows_names_of_outlook_time_zones() {
        // Outlook and Exchange name the zones as Windows does, not as the IANA database does
        let start = |tz: &str| {
            let ics = format!(
                "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:o1\r\nSUMMARY:Point\r\nDTSTART;TZID={tz}:20260115T090000\r\nDTEND;TZID={tz}:20260115T100000\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"
            );
            build_events(&parse_ics(&ics), 0, 4_000_000_000_000, &[])[0].start_ms
        };
        let nine_utc = start("Etc/UTC");
        let hour = 3_600_000;
        assert_eq!(start("Pacific Standard Time"), nine_utc + 8 * hour);
        assert_eq!(start("Eastern Standard Time"), nine_utc + 5 * hour);
        assert_eq!(start("GMT Standard Time"), nine_utc);
        assert_eq!(start("Romance Standard Time"), nine_utc - hour);
        assert_eq!(start("India Standard Time"), nine_utc - 5 * hour - hour / 2);
        // quoted, or in another case: the same zone
        assert_eq!(start("\"Pacific Standard Time\""), nine_utc + 8 * hour);
        assert_eq!(start("pacific standard time"), nine_utc + 8 * hour);
        // the IANA names are read as before, and an unknown name is still Paris
        assert_eq!(start("America/Los_Angeles"), nine_utc + 8 * hour);
        assert_eq!(start("Nulle Part"), nine_utc - hour);
    }

    #[test]
    fn a_whole_day_is_that_date_whatever_zone_the_calendar_adds() {
        // some calendars write a TZID on a date without time: the day must not slide to the evening before
        let day = |params: &str| {
            let ics = format!(
                "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:d1\r\nSUMMARY:Salon\r\nDTSTART;VALUE=DATE{params}:20260115\r\nDTEND;VALUE=DATE{params}:20260116\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"
            );
            let e = build_events(&parse_ics(&ics), 0, 4_000_000_000_000, &[]).remove(0);
            (e.start_ms, e.end_ms, e.all_day)
        };
        let plain = day("");
        assert!(plain.2);
        assert_eq!(day(";TZID=Tokyo Standard Time"), plain);
        assert_eq!(day(";TZID=Pacific Standard Time"), plain);
        assert_eq!(day(";TZID=Asia/Tokyo"), plain);
        assert_eq!(day(";TZID=America/Los_Angeles"), plain);

        // repeated every week, one day taken out: the date taken out carries the same TZID
        let ics = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:d2\r\nSUMMARY:Astreinte\r\nDTSTART;VALUE=DATE;TZID=Tokyo Standard Time:20260115\r\nDTEND;VALUE=DATE;TZID=Tokyo Standard Time:20260116\r\nRRULE:FREQ=WEEKLY;COUNT=3\r\nEXDATE;VALUE=DATE;TZID=Tokyo Standard Time:20260122\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
        let events = build_events(&parse_ics(ics), 0, 4_000_000_000_000, &[]);
        let week = 7 * DAY;
        assert_eq!(
            events.iter().map(|e| e.start_ms).collect::<Vec<_>>(),
            vec![plain.0, plain.0 + 2 * week]
        );
    }

    #[test]
    fn a_repeated_outlook_event_follows_the_summer_time_of_its_zone() {
        // every week at 9:00 in New York: 14:00 UTC in winter, 13:00 UTC in summer
        let ics = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:o2\r\nSUMMARY:Hebdo\r\nDTSTART;TZID=Eastern Standard Time:20260105T090000\r\nDTEND;TZID=Eastern Standard Time:20260105T093000\r\nRRULE:FREQ=WEEKLY;COUNT=30\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
        let events = build_events(&parse_ics(ics), 0, 4_000_000_000_000, &[]);
        let hour_utc = |e: &Event| (e.start_ms / 3_600_000) % 24;
        assert_eq!(hour_utc(&events[0]), 14);
        assert_eq!(hour_utc(events.last().unwrap()), 13);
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
    fn urls_are_stored_and_never_part_of_the_view() {
        let dir = tempfile::tempdir().unwrap();
        let agenda = Agenda::new(dir.path());
        assert!(!agenda.get_view().configured);
        assert!(agenda.get_view().calendars.is_empty());

        let pro = agenda
            .add(
                "Pro",
                "https://outlook.office365.com/owa/calendar/SECRET1/calendar.ics",
            )
            .unwrap();
        let perso = agenda
            .add(
                "",
                "https://calendar.google.com/calendar/ical/x/private-SECRET2/basic.ics",
            )
            .unwrap();
        assert_eq!(pro.name, "Pro");
        assert_eq!(pro.host, "outlook.office365.com");
        assert_eq!(perso.name, "Google Agenda");
        assert_eq!(pro.id.len(), 10);
        assert_ne!(pro.id, perso.id);
        assert_eq!(
            agenda.add(
                "Encore",
                "https://outlook.office365.com/owa/calendar/SECRET1/calendar.ics"
            ),
            Err("Cet agenda est déjà relié.".to_owned())
        );

        let file = fs::read_to_string(dir.path().join("agenda.json")).unwrap();
        assert!(file.contains("SECRET1") && file.contains("SECRET2"));
        let view = agenda.get_view();
        assert!(view.configured);
        assert_eq!(view.calendars.len(), 2);
        let json = serde_json::to_string(&view).unwrap();
        assert!(!json.contains("SECRET"), "{json}");
        assert!(
            !json.contains("/owa/") && !json.contains("/ical/"),
            "{json}"
        );

        assert!(agenda.remove(&pro.id));
        assert!(!agenda.remove(&pro.id));
        assert_eq!(agenda.get_view().calendars.len(), 1);
        agenda.clear();
        assert!(!dir.path().join("agenda.json").exists());
        assert!(!agenda.get_view().configured);
    }

    #[test]
    fn single_url_of_older_versions_is_migrated() {
        let dir = tempfile::tempdir().unwrap();
        let old =
            "https://calendar.google.com/calendar/ical/moi%40example.com/private-SECRET/basic.ics";
        fs::write(
            dir.path().join("agenda.json"),
            format!("{{\n  \"icalUrl\": \"{old}\"\n}}"),
        )
        .unwrap();
        let agenda = Agenda::new(dir.path());
        let list = agenda.get_view().calendars;
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "Google Agenda");
        assert_eq!(list[0].host, "calendar.google.com");
        // The id does not change from one read to the next, before anything is written.
        assert_eq!(agenda.get_view().calendars[0].id, list[0].id);

        agenda
            .add(
                "Nextcloud",
                "https://cloud.example.org/remote.php/dav/calendars/moi/perso?export",
            )
            .unwrap();
        let saved: Value =
            serde_json::from_str(&fs::read_to_string(dir.path().join("agenda.json")).unwrap())
                .unwrap();
        let cals = saved["calendars"].as_array().unwrap();
        assert_eq!(cals.len(), 2);
        assert_eq!(cals[0]["url"], old);
        assert_eq!(cals[0]["id"], list[0].id.as_str());
        // An older Nemos reinstalled over this one still reads the first calendar.
        assert_eq!(saved["icalUrl"], old);
    }

    #[test]
    fn link_is_checked_and_webcal_accepted() {
        assert_eq!(
            normalize_url(" webcal://p01-caldav.icloud.com/published/2/abc "),
            Ok("https://p01-caldav.icloud.com/published/2/abc".to_owned())
        );
        assert!(normalize_url("http://example.com/a.ics").is_err());
        assert!(normalize_url("https://exa mple.com/a.ics").is_err());
        assert!(normalize_url("éééééééé").is_err());
        assert_eq!(
            default_name("https://p01-caldav.icloud.com/published/2/abc"),
            "iCloud"
        );
        assert_eq!(
            default_name("https://outlook.live.com/owa/calendar/x/reachcalendar.ics"),
            "Outlook"
        );
        assert_eq!(
            default_name("https://ics.example.net/a.ics"),
            "ics.example.net"
        );
    }

    fn event(id: &str, start: i64, attendees: &[&str]) -> Event {
        Event {
            id: format!("{id}|{}", iso(start)),
            title: id.to_owned(),
            start: iso(start),
            end: iso(start + 3_600_000),
            all_day: false,
            location: String::new(),
            description: String::new(),
            organizer: None,
            attendees: attendees
                .iter()
                .map(|e| Person {
                    name: String::new(),
                    email: (*e).to_owned(),
                })
                .collect(),
            link: String::new(),
            start_ms: start,
            end_ms: start + 3_600_000,
        }
    }

    #[test]
    fn events_are_merged_sorted_and_deduplicated() {
        let t = 1_797_000_000_000i64;
        let pro = vec![
            event("a", t + 2 * DAY, &["moi@pro.example", "alice@example.com"]),
            event("shared", t + DAY, &["moi@pro.example", "moi@perso.example"]),
        ];
        let perso = vec![
            event("shared", t + DAY, &["moi@perso.example"]),
            event("b", t, &[]),
        ];
        let me = vec!["moi@pro.example".to_owned(), "moi@perso.example".to_owned()];
        let merged = merge_events(&[&pro, &perso], &me);
        let titles: Vec<&str> = merged.iter().map(|e| e.title.as_str()).collect();
        assert_eq!(titles, vec!["b", "shared", "a"]);
        // The owner of each calendar is the user: neither shows among the guests.
        assert!(merged[1].attendees.is_empty());
        assert_eq!(merged[2].attendees.len(), 1);
    }

    // A tiny HTTP server for the tests; the counter tells how many times a feed was downloaded.
    async fn serve(
        files: Vec<(&'static str, String)>,
    ) -> (String, Arc<std::sync::atomic::AtomicUsize>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let hits = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counter = hits.clone();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            while let Ok((mut sock, _)) = listener.accept().await {
                let mut buf = vec![0u8; 4096];
                let n = sock.read(&mut buf).await.unwrap_or(0);
                let head = String::from_utf8_lossy(&buf[..n]).to_string();
                let path = head.split_whitespace().nth(1).unwrap_or("").to_owned();
                counter.fetch_add(1, Ordering::SeqCst);
                let body = files
                    .iter()
                    .find(|(p, _)| *p == path)
                    .map(|(_, b)| b.clone());
                let reply = match body {
                    Some(b) => format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{b}",
                        b.len()
                    ),
                    None => {
                        "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                            .to_owned()
                    }
                };
                let _ = sock.write_all(reply.as_bytes()).await;
            }
        });
        (format!("http://{addr}"), hits)
    }

    fn ics(calname: &str, uid: &str, title: &str, start: i64) -> String {
        let at = |ms: i64| {
            chrono::DateTime::from_timestamp_millis(ms)
                .unwrap()
                .format("%Y%m%dT%H%M%SZ")
                .to_string()
        };
        format!(
            "BEGIN:VCALENDAR\r\nX-WR-CALNAME:{calname}\r\nBEGIN:VEVENT\r\nUID:{uid}\r\nSUMMARY:{title}\r\nDTSTART:{}\r\nDTEND:{}\r\nATTENDEE:mailto:{calname}\r\nATTENDEE:mailto:alice@example.com\r\nEND:VEVENT\r\nEND:VCALENDAR",
            at(start),
            at(start + 3_600_000)
        )
    }

    #[tokio::test]
    async fn two_calendars_show_together() {
        let soon = now_ms() + DAY;
        // Two servers, as two providers would be: timed events, not all-day ones.
        let (google, _) = serve(vec![(
            "/google.ics",
            ics("moi@gmail.example", "g1", "Dentiste", soon),
        )])
        .await;
        let (base, hits) = serve(vec![(
            "/outlook.ics",
            ics("moi@pro.example", "o1", "Comité", soon + 3_600_000),
        )])
        .await;
        let dir = tempfile::tempdir().unwrap();
        let agenda = Agenda::new(dir.path());
        let g = agenda
            .add("Perso", &format!("{google}/google.ics"))
            .unwrap();
        let o = agenda.add("Pro", &format!("{base}/outlook.ics")).unwrap();
        let broken = agenda.add("Vieux", &format!("{base}/gone.ics")).unwrap();
        // A test reads that calendar only, and its events show at once.
        assert_eq!(agenda.test_calendar(&o.id).await, Ok(1));
        assert_eq!(hits.load(Ordering::SeqCst), 1);
        assert_eq!(agenda.get_view().events.len(), 1);
        assert!(agenda.test_calendar("inconnu").await.is_err());

        let view = agenda.refresh(true).await;
        let titles: Vec<&str> = view.events.iter().map(|e| e.title.as_str()).collect();
        assert_eq!(titles, vec!["Dentiste", "Comité"]);
        assert!(view.events[0].id.starts_with("g1|"));
        assert!(view.events[1].id.starts_with("o1|"));
        assert!(view.events.iter().all(|e| !e.all_day));
        for e in &view.events {
            let mails: Vec<&str> = e.attendees.iter().map(|a| a.email.as_str()).collect();
            assert_eq!(mails, vec!["alice@example.com"]);
        }
        assert_eq!(view.me, vec!["moi@gmail.example", "moi@pro.example"]);
        let state = |id: &str| view.calendars.iter().find(|c| c.id == id).unwrap().clone();
        assert_eq!(state(&g.id).count, 1);
        assert_eq!(state(&g.id).error, "");
        assert!(!state(&broken.id).error.is_empty());
        assert!(view.error.starts_with("Vieux : "), "{}", view.error);
        assert!(!serde_json::to_string(&view).unwrap().contains(".ics"));

        assert!(agenda.remove(&o.id));
        let titles: Vec<String> = agenda
            .get_view()
            .events
            .into_iter()
            .map(|e| e.title)
            .collect();
        assert_eq!(titles, vec!["Dentiste"]);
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
        let call = Event {
            id: "v|s".to_owned(),
            title: "Point".to_owned(),
            link: "https://meet.example/a".to_owned(),
            ..event.clone()
        };
        agenda.store_for_test(vec![event.clone()], now);
        assert_eq!(
            agenda.starting_now().map(|e| e.title),
            Some("Rdv".to_owned())
        );
        // alone and without a link, it is no meeting
        assert!(agenda.meeting_now().is_none());
        agenda.store_for_test(vec![event, call], now);
        assert_eq!(
            agenda.meeting_now().map(|e| e.title),
            Some("Point".to_owned())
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
