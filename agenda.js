// The iCal URL is a secret: it stays in agenda.json and never goes back to the page.

const fs = require("fs");
const path = require("path");

const DEFAULT_TZ = "Europe/Paris";
const REFRESH_MS = 5 * 60 * 1000;
const DAY = 86400000;

let file = null;
let cache = { events: [], updatedAt: 0, error: "", me: [] };
let loading = null;

function init(dataDir) { file = path.join(dataDir, "agenda.json"); }

function readConfig() {
  try { return JSON.parse(fs.readFileSync(file, "utf8")); } catch (_) { return {}; }
}
function getUrl() { return String(readConfig().icalUrl || ""); }
function saveUrl(url) {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, JSON.stringify({ icalUrl: url }, null, 2), "utf8");
  cache = { events: [], updatedAt: 0, error: "", me: [] };
}
function clearUrl() {
  try { fs.unlinkSync(file); } catch (_) {}
  cache = { events: [], updatedAt: 0, error: "", me: [] };
}

function unescapeText(v) {
  return v.replace(/\\n/gi, "\n").replace(/\\([,;\\])/g, "$1");
}

function parseLines(text) {
  const lines = text.replace(/\r\n[ \t]/g, "").replace(/\n[ \t]/g, "").split(/\r?\n/);
  const out = [];
  for (const line of lines) {
    if (!line) continue;
    let i = 0, inQuote = false;
    for (; i < line.length; i++) {
      const c = line[i];
      if (c === '"') inQuote = !inQuote;
      else if (c === ":" && !inQuote) break;
    }
    const head = line.slice(0, i), value = line.slice(i + 1);
    const parts = head.split(";");
    const params = {};
    for (const p of parts.slice(1)) {
      const j = p.indexOf("=");
      if (j > 0) params[p.slice(0, j).toUpperCase()] = p.slice(j + 1).replace(/^"|"$/g, "");
    }
    out.push({ name: parts[0].toUpperCase(), params, value });
  }
  return out;
}

function parseIcs(text) {
  const events = [];
  let cur = null, depth = 0;
  for (const l of parseLines(text)) {
    if (l.name === "BEGIN" && l.value === "VEVENT") { cur = { attendees: [], exdates: [] }; depth = 0; continue; }
    if (!cur) continue;
    if (l.name === "BEGIN") { depth++; continue; }
    if (l.name === "END" && l.value !== "VEVENT") { depth--; continue; }
    if (l.name === "END" && l.value === "VEVENT") { events.push(cur); cur = null; continue; }
    if (depth > 0) continue;
    switch (l.name) {
      case "UID": cur.uid = l.value; break;
      case "SUMMARY": cur.title = unescapeText(l.value); break;
      case "DESCRIPTION": cur.description = unescapeText(l.value); break;
      case "LOCATION": cur.location = unescapeText(l.value); break;
      case "X-GOOGLE-CONFERENCE": cur.conference = l.value; break;
      case "STATUS": cur.status = l.value.toUpperCase(); break;
      case "DTSTART": cur.dtstart = l; break;
      case "DTEND": cur.dtend = l; break;
      case "DURATION": cur.duration = l.value; break;
      case "RRULE": cur.rrule = l.value; break;
      case "RECURRENCE-ID": cur.recurrenceId = l; break;
      case "EXDATE": cur.exdates.push(l); break;
      case "ORGANIZER": cur.organizer = person(l); break;
      case "ATTENDEE": cur.attendees.push(person(l)); break;
    }
  }
  return events;
}

// The calendar owner's address (#452), so the user is not listed among their own guests: Google names the
// primary calendar after it (X-WR-CALNAME) and puts it in the iCal URL (/calendar/ical/<address>/private-…).
function ownerEmails(text, url) {
  const out = new Set();
  const isMail = (s) => /^[^s@/]+@[^s@/]+.[^s@/]+$/.test(s);
  const name = parseLines(text).find((l) => l.name === "X-WR-CALNAME");
  if (name && isMail(name.value.trim())) out.add(name.value.trim().toLowerCase());
  try {
    for (const seg of new URL(url).pathname.split("/")) {
      const d = decodeURIComponent(seg);
      if (isMail(d)) out.add(d.toLowerCase());
    }
  } catch (_) {}
  return [...out];
}

function person(l) {
  const email = l.value.replace(/^mailto:/i, "");
  return { name: l.params.CN && l.params.CN !== email ? l.params.CN : "", email };
}

// Recurrences are computed on wall-clock times stored as UTC, so DST changes do not shift them.
function wallFromValue(v) {
  const m = /^(\d{4})(\d{2})(\d{2})(?:T(\d{2})(\d{2})(\d{2})(Z)?)?$/.exec(v.trim());
  if (!m) return null;
  return {
    wall: new Date(Date.UTC(+m[1], +m[2] - 1, +m[3], +(m[4] || 0), +(m[5] || 0), +(m[6] || 0))),
    allDay: !m[4],
    utc: !!m[7],
  };
}

function validTz(tz) {
  try { new Intl.DateTimeFormat("en", { timeZone: tz }); return tz; } catch (_) { return DEFAULT_TZ; }
}

const fmtCache = {};
function tzOffset(ms, tz) {
  const f = fmtCache[tz] || (fmtCache[tz] = new Intl.DateTimeFormat("en-US", {
    timeZone: tz, hourCycle: "h23", year: "numeric", month: "2-digit", day: "2-digit", hour: "2-digit", minute: "2-digit", second: "2-digit",
  }));
  const p = {};
  for (const x of f.formatToParts(new Date(ms))) p[x.type] = x.value;
  return Date.UTC(+p.year, +p.month - 1, +p.day, +p.hour, +p.minute, +p.second) - ms;
}

function wallToMs(wall, tz) {
  const guess = wall.getTime();
  let ms = guess - tzOffset(guess, tz);
  ms = guess - tzOffset(ms, tz); // Second pass: the offset can differ on the other side of a DST change.
  return ms;
}

function propToMs(prop, fallbackTz) {
  const w = wallFromValue(prop.value);
  if (!w) return null;
  if (w.utc) return { ms: w.wall.getTime(), allDay: false };
  return { ms: wallToMs(w.wall, validTz(prop.params.TZID || fallbackTz)), allDay: w.allDay };
}

function durationMs(d) {
  const m = /^([+-])?P(?:(\d+)W)?(?:(\d+)D)?(?:T(?:(\d+)H)?(?:(\d+)M)?(?:(\d+)S)?)?$/.exec(d || "");
  if (!m) return 0;
  const v = ((+m[2] || 0) * 7 * DAY) + ((+m[3] || 0) * DAY) + ((+m[4] || 0) * 3600000) + ((+m[5] || 0) * 60000) + ((+m[6] || 0) * 1000);
  return m[1] === "-" ? -v : v;
}

const WD = { SU: 0, MO: 1, TU: 2, WE: 3, TH: 4, FR: 5, SA: 6 };

function parseRrule(s) {
  const r = {};
  for (const part of s.split(";")) {
    const [k, v] = part.split("=");
    if (k && v) r[k.toUpperCase()] = v;
  }
  return r;
}

function addDays(d, n) { const x = new Date(d); x.setUTCDate(x.getUTCDate() + n); return x; }
function withDate(base, y, mo, day) {
  const x = new Date(Date.UTC(y, mo, day, base.getUTCHours(), base.getUTCMinutes(), base.getUTCSeconds()));
  return x.getUTCMonth() === ((mo % 12) + 12) % 12 ? x : null; // Skip impossible dates such as 31 February.
}
function nthWeekday(base, y, mo, wd, n) {
  if (n > 0) {
    const first = new Date(Date.UTC(y, mo, 1)).getUTCDay();
    return withDate(base, y, mo, 1 + ((wd - first + 7) % 7) + (n - 1) * 7);
  }
  const lastDay = new Date(Date.UTC(y, mo + 1, 0)).getUTCDate();
  const lastWd = new Date(Date.UTC(y, mo, lastDay)).getUTCDay();
  return withDate(base, y, mo, lastDay - ((lastWd - wd + 7) % 7) + (n + 1) * 7);
}

function expand(startWall, rule, untilWall) {
  const r = parseRrule(rule);
  const freq = r.FREQ, interval = Math.max(1, +r.INTERVAL || 1);
  const count = r.COUNT ? +r.COUNT : Infinity;
  let until = untilWall;
  if (r.UNTIL) { const u = wallFromValue(r.UNTIL); if (u && u.wall < until) until = u.utc ? u.wall : addDays(u.wall, u.allDay ? 1 : 0); }
  const byday = r.BYDAY ? r.BYDAY.split(",").map((x) => { const m = /^([+-]?\d+)?(SU|MO|TU|WE|TH|FR|SA)$/.exec(x); return m ? { n: m[1] ? +m[1] : 0, wd: WD[m[2]] } : null; }).filter(Boolean) : [];
  const bymd = r.BYMONTHDAY ? r.BYMONTHDAY.split(",").map(Number) : [];
  const out = [];
  let n = 0;
  const push = (d) => {
    if (!d || d < startWall || d > until || n >= count) return d && d > until;
    out.push(d); n++;
    return false;
  };
  for (let step = 0; step < 3000 && n < count; step++) {
    let cands = [];
    if (freq === "DAILY") cands = [addDays(startWall, step * interval)];
    else if (freq === "WEEKLY") {
      const weekStart = addDays(startWall, -((startWall.getUTCDay() + 6) % 7) + step * 7 * interval); // RRULE weeks start on Monday (RFC 5545 default).
      const days = byday.length ? byday.map((b) => b.wd) : [startWall.getUTCDay()];
      cands = days.map((wd) => addDays(weekStart, (wd + 6) % 7)).sort((a, b) => a - b);
    } else if (freq === "MONTHLY") {
      const y = startWall.getUTCFullYear(), mo = startWall.getUTCMonth() + step * interval;
      if (byday.length) cands = byday.map((b) => nthWeekday(startWall, y, mo, b.wd, b.n || 1));
      else if (bymd.length) cands = bymd.map((d) => d > 0 ? withDate(startWall, y, mo, d) : withDate(startWall, y, mo, new Date(Date.UTC(y, mo + 1, 0)).getUTCDate() + d + 1));
      else cands = [withDate(startWall, y, mo, startWall.getUTCDate())];
      cands = cands.filter(Boolean).sort((a, b) => a - b);
    } else if (freq === "YEARLY") {
      cands = [withDate(startWall, startWall.getUTCFullYear() + step * interval, startWall.getUTCMonth(), startWall.getUTCDate())];
    } else break;
    let past = false;
    for (const c of cands) if (push(c)) past = true;
    if (past) break;
    if (cands.length && cands[0] > until) break;
  }
  return out;
}

function buildEvents(raw, fromMs, toMs, me = []) {
  const overrides = new Map();
  for (const e of raw) {
    if (e.uid && e.recurrenceId) {
      const r = propToMs(e.recurrenceId, DEFAULT_TZ);
      if (r) overrides.set(e.uid + "|" + r.ms, e);
    }
  }
  const out = [];
  const add = (e, startMs, allDay, len) => {
    if (e.status === "CANCELLED") return;
    const endMs = startMs + len;
    if (endMs < fromMs || startMs > toMs) return;
    const text = (e.conference || "") + " " + (e.description || "") + " " + (e.location || "");
    const meet = /https:\/\/meet\.google\.com\/[a-z0-9-]+/i.exec(text) || /https:\/\/[\w.-]*zoom\.us\/j\/\S+/i.exec(text) || /https:\/\/teams\.microsoft\.com\/\S+/i.exec(text);
    out.push({
      id: (e.uid || "sans-id") + "|" + new Date(startMs).toISOString(),
      title: e.title || "(Sans titre)",
      start: new Date(startMs).toISOString(),
      end: new Date(endMs).toISOString(),
      allDay,
      location: e.location || "",
      description: (e.description || "").slice(0, 2000),
      organizer: e.organizer || null,
      attendees: e.attendees.filter((a) => !me.includes(String(a.email || "").toLowerCase())).slice(0, 50),
      link: meet ? meet[0].replace(/[>)\]]+$/, "") : "",
    });
  };

  for (const e of raw) {
    if (!e.dtstart || e.recurrenceId) continue;
    const s = propToMs(e.dtstart, DEFAULT_TZ);
    if (!s) continue;
    let len = 0;
    if (e.dtend) { const en = propToMs(e.dtend, DEFAULT_TZ); if (en) len = en.ms - s.ms; }
    else if (e.duration) len = durationMs(e.duration);
    else if (s.allDay) len = DAY;

    if (!e.rrule) { add(e, s.ms, s.allDay, len); continue; }

    const tz = s.allDay ? DEFAULT_TZ : validTz(e.dtstart.params.TZID || DEFAULT_TZ);
    const w = wallFromValue(e.dtstart.value);
    const startWall = w.utc ? new Date(s.ms + tzOffset(s.ms, tz)) : w.wall;
    const untilWall = new Date(toMs + tzOffset(toMs, tz) + DAY);
    const ex = new Set();
    for (const x of e.exdates) for (const v of x.value.split(",")) {
      const r = propToMs({ value: v, params: x.params }, tz);
      if (r) ex.add(r.ms);
    }
    for (const wall of expand(startWall, e.rrule, untilWall)) {
      const ms = s.allDay ? wallToMs(wall, DEFAULT_TZ) : wallToMs(wall, tz);
      if (ex.has(ms)) continue;
      const ov = overrides.get(e.uid + "|" + ms);
      if (ov) continue;
      add(e, ms, s.allDay, len);
    }
  }
  for (const ov of overrides.values()) {
    const s = propToMs(ov.dtstart, DEFAULT_TZ);
    if (!s) continue;
    let len = 0;
    if (ov.dtend) { const en = propToMs(ov.dtend, DEFAULT_TZ); if (en) len = en.ms - s.ms; }
    add(ov, s.ms, s.allDay, len);
  }
  return out.sort((a, b) => a.start.localeCompare(b.start));
}

async function download(url) {
  const res = await fetch(url, { signal: AbortSignal.timeout(15000), headers: { "User-Agent": "Jarvis" } });
  if (!res.ok) throw new Error(res.status === 404 ? "Adresse iCal introuvable (lien périmé ?)" : "L'agenda a répondu " + res.status);
  const text = await res.text();
  if (!/BEGIN:VCALENDAR/.test(text)) throw new Error("Ce lien ne renvoie pas un agenda au format iCal.");
  return text;
}

function windowNow() {
  const now = Date.now();
  return { from: now - DAY, to: now + 15 * DAY };
}

async function refresh(force = false) {
  const url = getUrl();
  if (!url) { cache = { events: [], updatedAt: 0, error: "", me: [] }; return cache; }
  if (!force && Date.now() - cache.updatedAt < REFRESH_MS) return cache;
  if (loading) return loading;
  loading = (async () => {
    try {
      const { from, to } = windowNow();
      const text = await download(url);
      const me = ownerEmails(text, url);
      cache = { events: buildEvents(parseIcs(text), from, to, me), updatedAt: Date.now(), error: "", me };
    } catch (e) {
      cache = { ...cache, updatedAt: Date.now(), error: e.message || "Agenda illisible." };
    } finally {
      loading = null;
    }
    return cache;
  })();
  return loading;
}

async function testUrl(url) {
  const { from, to } = windowNow();
  return buildEvents(parseIcs(await download(url)), from, to).length;
}

function startingNow() {
  const now = Date.now();
  return cache.events.find((e) => !e.allDay && now >= Date.parse(e.start) - 60000 && now <= Date.parse(e.start) + 5 * 60000) || null;
}

function summaryForPrompt() {
  const now = Date.now(), end = now + 7 * DAY;
  const list = cache.events.filter((e) => Date.parse(e.end) >= now - 3600000 && Date.parse(e.start) <= end).slice(0, 40);
  if (!list.length) return cache.updatedAt ? "Aucun rendez-vous dans les 7 prochains jours." : "";
  const day = (d) => d.toLocaleDateString("fr-FR", { weekday: "long", day: "numeric", month: "long", timeZone: DEFAULT_TZ });
  const time = (d) => d.toLocaleTimeString("fr-FR", { hour: "2-digit", minute: "2-digit", timeZone: DEFAULT_TZ });
  return list.map((e) => {
    const s = new Date(e.start), en = new Date(e.end);
    const who = e.attendees.map((a) => a.name || a.email).filter(Boolean).slice(0, 6).join(", ");
    return `- ${day(s)}${e.allDay ? " (toute la journée)" : ` de ${time(s)} à ${time(en)}`} : ${e.title}${who ? ` (avec ${who})` : ""}${e.location ? ` [lieu : ${e.location.slice(0, 80)}]` : ""}`;
  }).join("\n");
}

module.exports = { init, getUrl, saveUrl, clearUrl, refresh, testUrl, startingNow, summaryForPrompt, get cache() { return cache; },
  _test: { parseIcs, buildEvents, ownerEmails } };
