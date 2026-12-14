// True live transcription (#159): the meeting audio is streamed to Gemini's Live API (gemini-3.5-transcribe-live),
// which sends text back while people speak. Display only: the WAV chunks on disk stay the source of truth
// and are still transcribed one by one (transcribe.js). Node's own WebSocket, no dependency.
const MODEL = "gemini-3.5-transcribe-live";
const WS_URL = "wss://generativelanguage.googleapis.com/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent";
const RATE = 16000;
const SETUP_TIMEOUT = 10000;           // socket open + setupComplete
const ROTATE_MS = 9 * 60000;           // a Live transcription session lasts 10 min at most: open the next one before
const MAX_FAILS = 3;                   // failed connections in a row before giving up (back to chunks only)
const BACKOFF = [1000, 3000, 9000];
const BUFFER_MAX = RATE * 2 * 10;      // audio kept while (re)connecting: 10 s, older audio dropped (chunks have it)
const STABLE_MS = 60000;               // a session that lived this long resets the failure count

// BCP-47 hints for the app's languages (codes from the Live transcription docs); unknown = automatic detection.
const LANG = { fr: "fr-FR", en: "en-US", es: "es-ES", de: "de-DE", it: "it-IT", pt: "pt-BR", ru: "ru-RU", zh: "cmn-Hans-CN", ja: "ja-JP", hi: "hi-IN", bn: "bn-IN", ar: "ar-EG" };

const available = (WS = globalThis.WebSocket) => typeof WS === "function";

// Errors the service will repeat on every retry: bad key, refused setup, quota. Anything else is retried.
function fatal(code, reason) {
  return code === 1007 || code === 1008 || /quota|exhausted|exceeded|billing|permission|not found|not supported|api key/i.test(String(reason || ""));
}

function setupMessage({ language, words }) {
  const t = { languageCodes: LANG[language] ? [LANG[language]] : [] };
  const vocab = (words || []).map((w) => String(w).trim()).filter(Boolean).slice(0, 100);
  if (vocab.length) t.customVocabulary = vocab;
  return { setup: { model: "models/" + MODEL, generationConfig: { responseModalities: ["TEXT"] }, inputAudioTranscription: t } };
}

// One stream for one recording. Opens sessions, rotates them before their time limit, reconnects a bounded
// number of times, and calls onEnd(reason) once when it gives up. Callbacks:
//   onText(text)    finalized text of one utterance
//   onInterim(text) running hypothesis of the current utterance ("" once finalized)
//   onState(info)   { connected, ms } after each setup, for the log
function createStream({ apiKey, language = "fr", words = [], onText = () => {}, onInterim = () => {}, onState = () => {}, onEnd = () => {}, WS = globalThis.WebSocket, timers = { setTimeout, clearTimeout } }) {
  let ws = null, ready = false, closed = false, ended = false;
  let pending = [], pendingBytes = 0;
  let old = null, fails = 0, retryTimer = null, rotateTimer = null, openedAt = 0;

  function end(reason) {
    if (ended) return;
    ended = true;
    stop();
    onEnd(reason);
  }

  function connect() {
    if (closed) return;
    if (!available(WS)) return end("unsupported");
    const started = Date.now();
    let sock;
    try { sock = new WS(WS_URL, { headers: { "x-goog-api-key": apiKey } }); }
    catch (_) { return failed(0, "connect"); }
    try { sock.binaryType = "arraybuffer"; } catch (_) {}
    // Rotation: the old session gets no more audio but may still send its last text; retired once the new one is ready.
    const prev = ws;
    ws = sock;
    ready = false;
    if (prev && prev !== sock) old = prev;
    const setupTimer = timers.setTimeout(() => { if (ws === sock && !ready) { try { sock.close(); } catch (_) {} failed(0, "timeout"); } }, SETUP_TIMEOUT);
    sock.onopen = () => { try { sock.send(JSON.stringify(setupMessage({ language, words }))); } catch (_) {} };
    sock.onmessage = (ev) => {
      let msg;
      try {
        const raw = typeof ev.data === "string" ? ev.data : Buffer.from(ev.data).toString("utf8");
        msg = JSON.parse(raw);
      } catch (_) { return; }
      if (msg.setupComplete) {
        if (ws !== sock) return;
        timers.clearTimeout(setupTimer);
        ready = true;
        openedAt = Date.now();
        onState({ connected: true, ms: openedAt - started });
        // Rotation: the previous session hears the end of the stream, then closes once its last text is in.
        if (old) { retire(old); old = null; }
        flush();
        timers.clearTimeout(rotateTimer);
        rotateTimer = timers.setTimeout(rotate, ROTATE_MS);
        return;
      }
      const sc = msg.serverContent;
      if (sc && sc.interimInputTranscription) onInterim(String(sc.interimInputTranscription.text || ""));
      if (sc && sc.inputTranscription) {
        const text = String(sc.inputTranscription.text || "").trim();
        if (text) onText(text);
        onInterim("");
      }
      if (msg.goAway && ws === sock) rotate();
    };
    sock.onerror = () => {};
    sock.onclose = (ev) => {
      timers.clearTimeout(setupTimer);
      if (ws !== sock || closed) return;
      ws = null; ready = false;
      const code = ev && ev.code, reason = ev && ev.reason;
      if (fatal(code, reason)) return end(String(reason || "refused").slice(0, 120));
      failed(code, reason);
    };
  }

  function failed(code, reason) {
    if (closed) return;
    ws = null; ready = false;
    if (openedAt && Date.now() - openedAt > STABLE_MS) fails = 0;
    openedAt = 0;
    fails++;
    if (fails > MAX_FAILS) return end(String(reason || code || "error").slice(0, 120));
    timers.clearTimeout(retryTimer);
    retryTimer = timers.setTimeout(connect, BACKOFF[Math.min(fails - 1, BACKOFF.length - 1)]);
  }

  function retire(sock) {
    try { sock.send(JSON.stringify({ realtimeInput: { audioStreamEnd: true } })); } catch (_) {}
    timers.setTimeout(() => { try { sock.close(); } catch (_) {} }, 5000);
  }

  // Planned: does not count as a failure; audio waits in the buffer until the new session is ready.
  function rotate() {
    if (closed) return;
    timers.clearTimeout(rotateTimer);
    connect();
  }

  function flush() {
    if (!ready || !ws) return;
    const data = pending.length === 1 ? pending[0] : Buffer.concat(pending, pendingBytes);
    pending = []; pendingBytes = 0;
    if (!data.length) return;
    try { ws.send(JSON.stringify({ realtimeInput: { audio: { data: data.toString("base64"), mimeType: "audio/pcm;rate=" + RATE } } })); } catch (_) {}
  }

  // pcm: 16 kHz mono 16-bit little-endian.
  function push(pcm) {
    if (closed || !pcm || !pcm.length) return;
    pending.push(pcm);
    pendingBytes += pcm.length;
    while (pendingBytes > BUFFER_MAX && pending.length > 1) pendingBytes -= pending.shift().length;
    flush();
  }

  function stop() {
    if (closed) return;
    closed = true;
    timers.clearTimeout(retryTimer);
    timers.clearTimeout(rotateTimer);
    if (old) { try { old.close(); } catch (_) {} old = null; }
    const sock = ws;
    ws = null;
    if (sock) {
      if (ready) {
        // Let the last utterance come back before closing.
        try { sock.send(JSON.stringify({ realtimeInput: { audioStreamEnd: true } })); } catch (_) {}
        timers.setTimeout(() => { try { sock.close(); } catch (_) {} }, 3000);
      } else try { sock.close(); } catch (_) {}
    }
  }

  connect();
  return { push, stop, get ready() { return ready; } };
}

// Both tracks of the recorder mixed into one: the live text is shown without speakers, the chunks bring them.
function mix(mic, sys) {
  const n = Math.max(mic ? mic.length : 0, sys ? sys.length : 0) >> 1;
  const out = Buffer.alloc(n * 2);
  for (let i = 0; i < n; i++) {
    const a = mic && i * 2 + 1 < mic.length ? mic.readInt16LE(i * 2) : 0;
    const b = sys && i * 2 + 1 < sys.length ? sys.readInt16LE(i * 2) : 0;
    out.writeInt16LE(Math.max(-32768, Math.min(32767, a + b)), i * 2);
  }
  return out;
}

module.exports = { createStream, available, mix, MODEL, RATE, _test: { setupMessage, fatal, LANG, MAX_FAILS, ROTATE_MS } };
