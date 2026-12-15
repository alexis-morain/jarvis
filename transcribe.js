
const fs = require("fs");
const path = require("path");
const stt = require("./stt");
const chain = require("./chain");
const dictionary = require("./dictionary-store");
const { mix, RATE } = require("./stt-live");

// Peak under which a track is not sent for transcription. Real mics peak at 0.0005 to 0.002 in full speech, so keep it low.
const SILENCE = 0.0005;
let meetings = null;
let notify = () => {};
let onFinal = () => {};
// #412: the language spoken in the meeting, never the interface's: "auto" (detected per chunk) or a code chosen in the settings
let getMeetingLanguage = () => "auto";
// End-of-meeting AI clean-up (#363), wired by server.js: { enabled(), system(), complete(system, user) }.
let fix = null;
const queue = [];
let running = false;
let pauseUntil = 0;
let wake = null;   // lets retry() cut a pause short
let notifyHealth = () => {};
// Meetings whose transcription is blocked: id -> { code, error }. Kept until no chunk is stuck any more, so the
// banner survives a page reload and chunks given up after 6 tries stay visible.
const health = new Map();
// transcription.log in the data folder: one line per chunk event, so a late transcript can be measured at the user's.
// Never a key nor transcribed text: ids, timings, engine, counts and a sanitised error only.
let logFile = null;
const LOG_MAX = 512 * 1024;

function log(event, j, fields = {}) {
  if (!logFile) return;
  // A chunk event carries rec and index; the end-of-meeting events (fix pass) carry the id only.
  let who = String(j.id || "");
  if (j.rec) who += ` r${j.rec}`;
  if (j.index !== undefined && j.index !== null) who += ` #${j.index}`;
  const parts = [new Date().toISOString(), event, who];
  for (const [k, v] of Object.entries(fields)) if (v !== undefined && v !== null && v !== "") parts.push(`${k}=${v}`);
  try {
    // Simple rotation: past the size limit the file becomes transcription.old.log (one previous file kept).
    if (fs.existsSync(logFile) && fs.statSync(logFile).size > LOG_MAX) fs.renameSync(logFile, logFile.replace(/\.log$/, ".old.log"));
    fs.appendFileSync(logFile, parts.join(" ") + "\n", "utf8");
  } catch (_) {}
}

// Error details come from the provider: strip anything that looks like a key and keep one short line.
function cleanError(e) {
  return JSON.stringify(String(e || "")
    .replace(/(key|token|authorization|bearer)[=: ]+\S+/gi, "$1=***")
    .replace(/\b(AIza[\w-]{10,}|sk-[\w-]{10,}|gsk_[\w-]{10,})/g, "***")
    .replace(/\s+/g, " ")
    .slice(0, 200));
}

// The rate-limit headers that explain why a model was left behind (#363): never a key nor a text.
const RATE_FIELDS = ["retry-after", "x-ratelimit-remaining-requests", "x-ratelimit-reset-requests", "x-ratelimit-remaining-tokens", "x-ratelimit-reset-tokens"];
const rateLine = (headers) => !headers ? "" : RATE_FIELDS
  .filter((k) => headers[k] !== undefined && headers[k] !== null && String(headers[k]).trim() !== "")
  .map((k) => `${k}:${headers[k]}`).join(",").slice(0, 200);

function init(opts) {
  meetings = opts.meetings;
  if (opts.notify) notify = opts.notify;
  if (opts.getMeetingLanguage) getMeetingLanguage = opts.getMeetingLanguage;
  if (opts.onFinal) onFinal = opts.onFinal;
  if (opts.onHealth) notifyHealth = opts.onHealth;
  if (opts.fixMeeting) fix = opts.fixMeeting;
  if (opts.dataDir) {
    try { fs.mkdirSync(opts.dataDir, { recursive: true }); } catch (_) {}
    logFile = path.join(opts.dataDir, "transcription.log");
  }
  setTimeout(resumePending, 5000);
  setInterval(resumePending, 5 * 60000).unref();
}

// Live mode sends a chunk every few seconds: past this many chunks waiting, or at the first failure, the engine
// cannot keep up and the recorder goes back to 15-30 s chunks for the rest of the recording.
const LIVE_BACKLOG = 4;
function liveOff(j, reason) {
  if (meetings.isLive && meetings.isLive(j.id) && meetings.setLive(false, reason)) log("live-off", j, { reason });
}

const key = (j) => `${j.id}|${j.rec}|${j.index}`;
function enqueue(id, entry) {
  const j = { id, rec: entry.rec || 1, index: entry.index };
  if (!queue.some((q) => key(q) === key(j))) {
    queue.push(j);
    log("queued", j, { queue: queue.length });
    // Tell the page right away, so the dots show from the first chunk instead of after its transcript comes back.
    const pending = pendingCount(id);
    notify(id, { pending });
    if (pending > LIVE_BACKLOG) liveOff(j, "slow");
  }
  pump();
}

function resumePending() {
  for (const n of meetings.list()) {
    const m = meetings.read(n.id);
    if (!m) continue;
    for (const c of m.chunks) if (c.audio && !c.transcribed) enqueue(m.id, c);
  }
}

// Chunks that still have their audio but no text, and are not waiting in the queue (given up after 6 tries).
function stuckCount(id) {
  const m = meetings.read(id);
  if (!m) return 0;
  return m.chunks.filter((c) => c.audio && !c.transcribed && !queue.some((q) => key(q) === key({ id, rec: c.rec || 1, index: c.index }))).length;
}

function setHealth(id, code, error) {
  const old = health.get(id);
  if (old && old.code === code && old.error === error) return;
  health.set(id, { code, error });
  notifyHealth(healthList());
}
function clearHealth(id) {
  if (health.has(id) && !stuckCount(id)) { health.delete(id); notifyHealth(healthList()); }
}
function healthList() {
  const out = [];
  for (const [id, h] of health) {
    const m = meetings.read(id);
    const pending = pendingCount(id);
    if (!m || !pending) { health.delete(id); continue; }
    out.push({ id, title: m.title || "", code: h.code, error: h.error, pending });
  }
  return out;
}

// "Réessayer": forget the pause and the tries, and queue every chunk that still has audio and no text
// (also the ones given up after 6 tries). One meeting, or all of them without id.
function retry(id) {
  pauseUntil = 0;
  const ids = id ? [id] : meetings.list().map((n) => n.id);
  let count = 0;
  for (const mid of ids) {
    const m = meetings.read(mid);
    if (!m) continue;
    for (const c of m.chunks) {
      if (!c.audio || c.transcribed) continue;
      const j = { id: mid, rec: c.rec || 1, index: c.index };
      const q = queue.find((x) => key(x) === key(j));
      if (q) q.tries = 0; else queue.push(j);
      count++;
    }
  }
  if (wake) wake();
  pump();
  return count;
}

function pendingCount(id) {
  const m = meetings.read(id);
  return m ? m.chunks.filter((c) => !c.transcribed && c.audio).length : 0;
}

async function pump() {
  if (running) return;
  running = true;
  try {
    while (queue.length) {
      const wait = pauseUntil - Date.now();
      if (wait > 0) {
        // #363: a pause of the queue is written to the log, with the reason of the last failure.
        log("paused", queue[0], { ms: wait, reason: queue[0].pauseCode || "" });
        await new Promise((r) => { const t = setTimeout(r, wait); wake = () => { clearTimeout(t); r(); }; });
        wake = null;
        log("resumed", queue[0], { ms: wait });
      }
      const j = queue[0];
      const r = await handle(j).catch((e) => ({ retry: true, error: e.message }));
      if (r && r.retry) {
        // The chunk stays at the head of the queue, so a quota or network error retries it later.
        j.tries = (j.tries || 0) + 1;
        j.pauseCode = r.code || "";
        log(j.tries >= 6 ? "gave-up" : "failed", j, { ms: r.ms, code: r.code || "unknown", try: j.tries, error: cleanError(r.error) });
        if (j.tries >= 6) { queue.shift(); console.error("[Jarvis] Transcription abandonnée pour l'instant :", r.error); }
        else pauseUntil = Date.now() + Math.min(5 * 60000, 20000 * j.tries);
        liveOff(j, "error");
        setHealth(j.id, r.code || "unknown", r.error || "");
        notify(j.id, { pending: pendingCount(j.id), missing: missingOf(j.id), error: r.error || "", errorCode: r.code || "" });
        continue;
      }
      queue.shift();
    }
  } finally {
    running = false;
  }
}

// ---- True live stream (#159) ----
// Display only: the text that comes back is kept in memory and shown under the transcript until the chunks covering
// it are transcribed. One recording at a time, so one stream. live = what the page shows for the last streamed meeting.
const NO_AUDIO_MS = 8000;   // an older Jarvis.exe ignores the "stream" command: no audio after this = give up
const LIVE_MAX = 300;
let stream = null;
let live = null;            // { id, rec, entries: [{ pos, text }], interim }
let liveTimer = null;

// End of the audio already transcribed for this recording: chunks in order, stopping at the first one still waiting.
function coveredUntil(m, rec) {
  let end = 0;
  for (const c of m.chunks.filter((x) => (x.rec || 1) === rec).sort((a, b) => a.index - b.index)) {
    if (c.audio && !c.transcribed) break;
    end = Math.max(end, (c.offset || 0) + (c.duration || 0));
  }
  return end;
}

// Live text not yet covered by the transcript. pos = where the stream was when the text came back, so the
// utterance ended a little before it: one second of slack.
function liveView(id, m = null) {
  if (!live || live.id !== id) return null;
  m = m || meetings.read(id);
  const covered = m ? coveredUntil(m, live.rec) : 0;
  live.entries = live.entries.filter((e) => e.pos - 1 > covered);
  return { text: live.entries.map((e) => e.text), interim: live.interim || "", streaming: !!(stream && stream.id === id) };
}

// Interim hypotheses come several times a second: one page update per 150 ms at most.
function pushLive(now) {
  if (!live) return;
  if (liveTimer && !now) return;
  clearTimeout(liveTimer);
  liveTimer = setTimeout(() => { liveTimer = null; if (live) notify(live.id, { live: liveView(live.id) }); }, now ? 0 : 150);
}

function streamStop() {
  const s = stream;
  if (!s) return;
  stream = null;
  clearTimeout(s.watchdog);
  s.conn.stop();
  pushLive(true);
}

function streamStart(id, rec) {
  streamStop();
  const j = { id, rec, index: 0 };
  live = { id, rec, entries: [], interim: "" };
  const s = { id, rec, pos: 0, gotPcm: false, live };
  const giveUp = (reason) => {
    if (stream !== s) return;
    log("live-off", j, { reason: "stream", error: cleanError(reason) });
    streamStop();
    meetings.streamFailed(id, "stream");
  };
  s.conn = stt.openLive({
    onText: (text) => {
      s.live.entries.push({ pos: s.pos, text });
      if (s.live.entries.length > LIVE_MAX) s.live.entries.shift();
      s.live.interim = "";
      if (live === s.live) pushLive(true);
    },
    onInterim: (text) => { if (text !== s.live.interim) { s.live.interim = text; if (live === s.live) pushLive(false); } },
    onState: ({ ms }) => log("live-on", j, { ms }),
    onEnd: giveUp,
  });
  s.watchdog = setTimeout(() => { if (!s.gotPcm) giveUp("no audio from the recorder"); }, NO_AUDIO_MS);
  stream = s;
  log("live-start", j);
}

function onStream(id, rec, on) {
  if (on) streamStart(id, rec);
  else if (stream && stream.id === id) streamStop();
}

// mic, sys: the two tracks of the same samples (16 kHz mono 16-bit); at: first sample since the recording started.
function livePcm(id, rec, at, mic, sys) {
  const s = stream;
  if (!s || s.id !== id || s.rec !== rec) return false;
  const pcm = mix(mic, sys);
  if (!pcm.length) return false;
  s.gotPcm = true;
  s.pos = (at + pcm.length / 2) / RATE;
  s.conn.push(pcm);
  return true;
}

const missingOf = (id) => { const m = meetings.read(id); return m ? meetings.missingChunks(m) : []; };

function wav(dir, rel) {
  if (!rel) return null;
  const f = path.join(dir, rel);
  return fs.existsSync(f) ? fs.readFileSync(f) : null;
}

function cleanupAudio(m, c) {
  const dir = path.join(meetings.dirOf(m.id), "audio");
  for (const rel of [c.mic, c.sys]) if (rel) try { fs.unlinkSync(path.join(dir, rel)); } catch (_) {}
  c.audio = false; c.mic = null; c.sys = null;
  // Jarvis.exe keeps writing chunks into audio/rN while recording: the folders go only once it has stopped.
  if (m.status !== "enregistrement") pruneAudioDirs(m);
}

function pruneAudioDirs(m) {
  const dir = path.join(meetings.dirOf(m.id), "audio");
  try {
    for (const sub of fs.readdirSync(dir)) {
      const p = path.join(dir, sub);
      if (fs.statSync(p).isDirectory() && !fs.readdirSync(p).length) fs.rmdirSync(p);
    }
    if (!fs.readdirSync(dir).length) fs.rmdirSync(dir);
  } catch (_) {}
}

// Language detection goes wrong on a quiet or very short chunk (Whisper then translates, #412): once the meeting has a
// clear dominant language (2 chunks at least, two thirds of them), such a chunk is sent with it.
const QUIET_PEAK = 0.05, SHORT_CHUNK = 8;
// What Whisper writes on a near-silent chunk (#477: 11 min of a forgotten recording gave "Merci beaucoup." and
// "partager cette vidéo avec vos amis !"). Dropped only when the chunk is that quiet: a real "Merci." stays.
const SILENT_PHRASES = /^(merci( beaucoup| à (tous|vous))?|au revoir|bonne (journée|soirée)|à bientôt|n'hésitez pas à .*|.*(partager cette vidéo|abonnez-vous|vos amis).*|thank you( very much)?|bye)[\s.!…]*$/i;
const quietChunk = (c) => Math.max(c.micPeak || 0, c.sysPeak || 0) < ((meetings && meetings.IDLE_PEAK) || 0.003);
function dominantLanguage(m) {
  const count = {};
  let n = 0;
  for (const c of m.chunks || []) if (c.lang) { count[c.lang] = (count[c.lang] || 0) + 1; n++; }
  const [best, k] = Object.entries(count).sort((a, b) => b[1] - a[1])[0] || [];
  return n >= 2 && k * 3 >= n * 2 ? best : "";
}
function chunkLanguage(m, c) {
  const set = String(getMeetingLanguage() || "auto");
  if (set !== "auto") return set;
  const weak = Math.max(c.micPeak || 0, c.sysPeak || 0) < QUIET_PEAK || (c.duration || 30) < SHORT_CHUNK;
  return (weak && dominantLanguage(m)) || "auto";
}

async function handle(j) {
  const m = meetings.read(j.id);
  if (!m) return;
  const c = m.chunks.find((x) => (x.rec || 1) === j.rec && x.index === j.index);
  if (!c || c.transcribed) return;
  const dir = path.join(meetings.dirOf(m.id), "audio");
  const hasMic = c.micPeak >= SILENCE, hasPc = c.sysPeak >= SILENCE;
  const mic = hasMic ? wav(dir, c.mic) : null;
  const pc = hasPc ? wav(dir, c.sys) : null;
  let segments = [];
  let used = null, detected = "";
  let ms = 0;
  if (mic || pc) {
    log("start", j, { tracks: [mic && "mic", pc && "pc"].filter(Boolean).join("+"), bytes: (mic ? mic.length : 0) + (pc ? pc.length : 0) });
    const t0 = Date.now();
    const r = await stt.transcribeChunk({ mic, pc }, {
      language: chunkLanguage(m, c), attendees: m.attendees || [], duration: c.duration || 30,
      // #363: each model left behind during the chain is written to the log, with its reason and headers.
      onFailure: (item, f, kind) => log("switch", j, { model: chain.labelOf(item), code: f.status || (f.timedOut ? "timeout" : 0), reason: kind, rate: rateLine(f.headers) }),
    })
      .catch((e) => ({ retry: true, error: e.message }));
    ms = Date.now() - t0;
    if (r.retry) return { ...r, ms };
    segments = r.segments || [];
    used = r.used;
    detected = r.language || "";
  }
  // A backup service of the chain may have answered: the privacy badge must name it.
  const engine = (used && used.engine) || stt.currentEngine();
  const host = used ? used.host : stt.transcriptionHost();
  // The user or another chunk may have changed the note during the call.
  const fresh = meetings.read(j.id);
  if (!fresh) return;
  const fc = fresh.chunks.find((x) => (x.rec || 1) === j.rec && x.index === j.index);
  if (!fc || fc.transcribed) return;
  const recInfo = (fresh.recordings || []).find((r) => r.rec === j.rec);
  const base = recInfo ? Date.parse(recInfo.startedAt) : Date.parse(fresh.startedAt || fresh.createdAt);
  const hush = quietChunk(fc);
  const added = segments
    .filter((s) => s && String(s.text || "").trim() && !(hush && SILENT_PHRASES.test(String(s.text).trim())))
    .map((s, i) => {
      const me = s.track === "mic";
      const start = Math.max(0, Math.min(+s.start_time || 0, fc.duration || 30));
      const end = Math.max(start, Math.min(+s.end_time || start, fc.duration || 30));
      return {
        id: `${j.rec}-${j.index}-${i}`,
        rec: j.rec,
        chunk: j.index,
        source: me ? "microphone" : "speaker",
        attribution: me ? "me" : "them",
        speaker: me ? "Moi" : String(s.speaker || "Les autres").slice(0, 60),
        start_time: +(fc.offset + start).toFixed(2),
        end_time: +(fc.offset + end).toFixed(2),
        at: new Date(base + (fc.offset + start) * 1000).toISOString(),
        text: String(s.text).trim(),
      };
    });
  const others = fresh.transcript.filter((s) => !(s.rec === j.rec && s.chunk === j.index));
  const kept = dropOverlapped(others, added, fc);
  fresh.transcript = others.concat(kept).sort((a, b) => a.at.localeCompare(b.at));
  fc.transcribed = true;
  fc.transcribedAt = new Date().toISOString();
  if (mic || pc) fc.transcribeMs = ms;
  if (detected && added.length) fc.lang = detected;   // what Whisper heard (#412), for the meeting's dominant language
  // Both tracks under the threshold: nothing was sent (kept in reunion.json for diagnosis, never shown).
  if (!hasMic && !hasPc) fc.silent = true;
  fc.engine = engine;
  fresh.engines = [...new Set([...(fresh.engines || []), engine])];
  if (host) fresh.engineHosts = [...new Set([...(fresh.engineHosts || []), host])];
  cleanupAudio(fresh, fc);
  log(mic || pc ? "done" : "silent", j, mic || pc ? { ms, engine, host, segments: added.length } : {});
  const final = finalPass(fresh);
  if (!final) {
    // #363: stitch what the transcript already covers, without waiting for the last chunk (coveredUntil).
    const limit = coveredUntil(fresh, j.rec);
    if (limit > 0) fresh.transcript = stitchSegments(fresh, limit);
  }
  meetings.write(fresh);
  clearHealth(j.id);
  const lv = liveView(j.id, fresh);
  notify(j.id, { segments: fresh.transcript, pending: pendingCount(j.id), missing: meetings.missingChunks(fresh), error: "", errorCode: "", ...(lv ? { live: lv } : {}) });
  if (final) await fixMeetingPass(j.id);
}

// Consecutive segments of the same speaker, less than 3 s apart, become one block. `limit` bounds how far
// the stitching may go (#363): everything before the first chunk still waiting can be stitched at once
// (coveredUntil), the rest keeps its shape until its chunk comes back. null = everything (final pass).
function stitchSegments(m, limit = null) {
  const out = [];
  for (const s of m.transcript) {
    const p = out[out.length - 1];
    if ((limit === null || s.start_time < limit) && p && p.speaker === s.speaker && p.attribution === s.attribution
      && s.rec === p.rec && s.start_time - p.end_time < 3 && (p.text.length + s.text.length) < 1200) {
      p.text += " " + s.text;
      p.end_time = Math.max(p.end_time, s.end_time);
    } else out.push({ ...s });
  }
  return out;
}

function finalPass(m) {
  const done = m.status === "enregistrée" && m.chunks.every((c) => c.transcribed || !c.audio);
  if (!done || m.transcriptFinal) return false;
  m.transcript = stitchSegments(m);
  m.transcriptFinal = true;
  return true;
}

// ---- Overlapping chunks (#363) ----
// The recorder writes the last seconds of a chunk at the head of the next one, so no word is cut in two.
// At assembly, the segments of the shared window that only repeat what the previous chunk already
// transcribed (the same words, cut differently) are dropped.
const OVERLAP_MATCH = 0.6;
const overlapWords = (t) => String(t).toLowerCase().normalize("NFD").replace(/[\u0300-\u036f]/g, "").replace(/[^a-z0-9 ]/g, " ").split(/\s+/).filter((w) => w.length > 2);
function dropOverlapped(existing, added, fc) {
  const overlap = +fc.overlap || 0;
  if (!(overlap > 0)) return added;
  const zoneEnd = (fc.offset || 0) + overlap + 0.5;
  const prev = existing.filter((s) => (s.rec || 1) === (fc.rec || 1) && s.chunk < fc.index && s.end_time > (fc.offset || 0) - 1 && s.start_time < zoneEnd);
  if (!prev.length) return added;
  return added.filter((a) => {
    if (a.start_time >= zoneEnd) return true;
    const aw = overlapWords(a.text);
    if (!aw.length) return true;
    return !prev.some((p) => {
      if (p.end_time < a.start_time - 1 || p.start_time > a.end_time + 1) return false;
      const pw = new Set(overlapWords(p.text));
      return aw.filter((w) => pw.has(w)).length / aw.length >= OVERLAP_MATCH;
    });
  });
}

// ---- AI clean-up of the transcript at the end of a meeting (#363) ----
// One chat call per batch of segments, with a little context around each batch. Only the text of the
// segments changes: ids, speakers and times are kept. The raw transcript is kept in transcriptRaw so the
// user can go back; on any failure the raw version stays and the log says why.
const FIX_BATCH_CHARS = 6000;
const FIX_CONTEXT = 2;
let fixBatchChars = FIX_BATCH_CHARS;   // lowered by the tests

// Batches of consecutive segments, each about fixBatchChars of transcript.
function fixBatches(transcript) {
  const batches = [];
  let batch = [], chars = 0;
  for (const s of transcript) {
    batch.push(s);
    chars += s.text.length;
    if (chars >= fixBatchChars) { batches.push(batch); batch = []; chars = 0; }
  }
  if (batch.length) batches.push(batch);
  return batches;
}

// The editable instruction is built by server.js (prompts.effective("meeting")); the meeting's context
// goes in the user message: title, participants, notes taken during the meeting, dictionary words.
function fixUserPrompt(m, batch, all) {
  const at = (s) => ({ i: s.id, speaker: s.speaker, text: s.text });
  const k0 = all.indexOf(batch[0]), k1 = all.indexOf(batch[batch.length - 1]);
  const context = all.slice(Math.max(0, k0 - FIX_CONTEXT), k0).map(at)
    .concat(all.slice(k1 + 1, k1 + 1 + FIX_CONTEXT).map(at));
  const who = (m.attendees || []).map((a) => (typeof a === "string" ? a : a.name || a.email)).filter(Boolean);
  const hint = dictionary.wordsHint();
  return [
    `RÉUNION : ${m.title || "sans titre"}`,
    who.length ? `PARTICIPANTS : ${who.join(", ")}` : "",
    m.notes ? `NOTES PRISES PENDANT LA RÉUNION :\n${String(m.notes).slice(0, 2000)}` : "",
    hint ? `VOCABULAIRE : ${hint}` : "",
    "",
    "Segments voisins, pour le contexte seulement (ne pas les corriger, ne pas les renvoyer) :",
    JSON.stringify(context),
    "",
    "Segments à corriger, avec leur id :",
    JSON.stringify(batch.map(at)),
  ].filter((x) => x !== "").join("\n");
}

// The answer is a JSON array [{ i, text }]; code fences and chatter around it are tolerated.
function parseFixes(raw) {
  const t = String(raw || "").replace(/```(?:json)?/gi, "");
  const at = t.indexOf("["), end = t.lastIndexOf("]");
  if (at === -1 || end <= at) return null;
  try {
    const list = JSON.parse(t.slice(at, end + 1));
    if (!Array.isArray(list)) return null;
    const out = new Map();
    for (const c of list) if (c && typeof c === "object" && c.i !== undefined && c.i !== null && typeof c.text === "string") out.set(String(c.i), c.text);
    return out.size ? out : null;
  } catch (_) { return null; }
}

// A segment made only of hesitations ("euh…", "hum, ben"): the one case where an empty correction is trusted (#407).
const FILLER = /^(?:euh+|heu+|hum+|hm+|mm+h*|ben|bah|ah+|oh+|eh+|uh+|um+|erm+|hmm+)$/i;
const fillerOnly = (text) => {
  const words = String(text || "").toLowerCase().replace(/[.,;:!?…«»"'’()\-–—]/g, " ").split(/\s+/).filter(Boolean);
  if (!words.length) return true;
  return words.every((w) => FILLER.test(w));
};

// Replaces the text of the segments the AI corrected. A runaway answer is not a correction, and neither is an
// empty one, unless the segment held nothing but hesitations: that segment is then dropped (transcriptRaw keeps it).
function applyFixes(transcript, fixes) {
  let n = 0;
  for (let k = transcript.length - 1; k >= 0; k--) {
    const s = transcript[k];
    const t = fixes.get(String(s.id));
    if (t === undefined) continue;
    const v = t.trim();
    if (!v) { if (fillerOnly(s.text)) { transcript.splice(k, 1); n++; } continue; }
    if (v.length <= s.text.length * 3 + 200) { if (v !== s.text) n++; s.text = v; }
  }
  return n;
}

async function fixMeetingPass(id) {
  const m = meetings.read(id);
  if (!m) return;
  const ready = m.transcriptFinal && m.transcript.length && !m.transcriptFixed && fix && fix.enabled() && fix.system && fix.complete;
  if (!ready) { onFinal(id); return; }
  const t0 = Date.now();
  const raw = m.transcript.map((s) => ({ ...s }));
  const batches = fixBatches(m.transcript);
  const system = fix.system().trim()
    + "\n\nSORTIE : renvoie UNIQUEMENT un JSON : [{\"i\": \"id du segment\", \"text\": \"texte corrigé\"}]. Aucun texte hors du JSON.";
  const fixes = new Map();
  for (let b = 0; b < batches.length; b++) {
    let answer = null;
    try { answer = await fix.complete(system, fixUserPrompt(m, batches[b], m.transcript)); } catch (_) {}
    const got = answer ? parseFixes(answer) : null;
    if (!got) {
      // a failed batch gives up the whole pass: the raw transcript stays as it is
      log("fix-failed", { id }, { batch: b + 1, of: batches.length });
      onFinal(id);
      return;
    }
    for (const [k, v] of got) fixes.set(k, v);
  }
  m.transcriptRaw = raw;
  const changed = applyFixes(m.transcript, fixes);
  m.transcriptFixed = true;
  m.transcriptFixedAt = new Date().toISOString();
  meetings.write(m);
  log("fix-done", { id }, { batches: batches.length, segments: m.transcript.length, changed, ms: Date.now() - t0 });
  notify(id, { segments: m.transcript });
  onFinal(id);
}

function onRecordingEnded(id) {
  const m = meetings.read(id);
  if (!m) return;
  m.transcriptFinal = false;
  pruneAudioDirs(m);
  const final = finalPass(m);
  meetings.write(m);
  if (final) {
    notify(id, { segments: m.transcript, pending: 0, missing: [], error: "" });
    fixMeetingPass(id).catch(() => {});
  }
}

module.exports = {
  _silentPhrase: (t, c) => quietChunk(c) && SILENT_PHRASES.test(String(t).trim()),
  init, enqueue, pendingCount, onRecordingEnded, resumePending, retry, health: healthList,
  streamReady: () => stt.liveReady(), onStream, livePcm, liveView,
  _test: { finalPass, chunkLanguage, dominantLanguage, stitchSegments, dropOverlapped, fixBatches, fixUserPrompt, parseFixes, applyFixes, fillerOnly, fixMeetingPass, setFixBatchChars: (n) => { fixBatchChars = n; }, queue, health, coveredUntil },
};
