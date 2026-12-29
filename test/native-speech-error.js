// An error of the system's speech engine (microphone or speech recognition refused, no engine) must be said, and the
// voice mode must end. startNativePTT() and listenHandsFree() (public/app.js) called a T() that does not exist there:
// "Can't find variable: T", nothing said, hands-free left on with nobody listening.
// Run: node test/native-speech-error.js
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const app = fs.readFileSync(path.join(__dirname, "..", "public", "app.js"), "utf8");
const fn = (name) => {
  const a = app.indexOf("\nfunction " + name + "(");
  assert.ok(a >= 0, name + " not found in app.js");
  return app.slice(a, app.indexOf("\n}\n", a) + 3);
};

// The functions as the page has them, with only what they touch around them. `SR` is the browser's own recognition:
// absent by default here, present in the last cases (a WKWebView on Mac has webkitSpeechRecognition).
const tick = () => new Promise((r) => setImmediate(r));
const mayListen = app.match(/\nconst browserMayListen = .*\n/)[0];
const page = (started = "s1", SR, staysHere = false) => {
  const seen = { said: [], modes: [], finished: [], restarted: [], stopped: [] };
  let onEvent = null;
  const ctx = {
    window: { tr: (s) => "tr(" + s + ")", NemosSpeech: { message: (code) => "moteur:" + code, stop: (id) => seen.stopped.push(id), staysHere: () => staysHere } },
    SR, sttEngine: "apple", nativeSession: "", listenMode: null, busy: false,
    continuousDictation: false, pttBuffer: "", pttInterim: "", pttDictate: false, pttClip: false, pttReleased: false,
    interimEl: { textContent: "" }, sphere: { kick() {} },
    stopSpeaking() {}, stopRecognition() {}, nativeSpeechFinish() {}, relayLevel() {},
    startPTT: (...a) => seen.restarted.push([ctx.sttEngine, ...a]),
    nativeSpeechStop() { ctx.nativeSession = ""; },
    dictatingToApp: () => false, pttStatus: () => "",
    setMode: (mode, text) => seen.modes.push([mode, text]),
    addMsg: (kind, text) => seen.said.push([kind, text]),
    finishPTT: (...a) => seen.finished.push(a),
    // like the page's: the session is known once the engine has answered
    nativeSpeechStart: (mode, f) => { onEvent = f; return Promise.resolve(started).then((id) => { ctx.nativeSession = id || ""; return id; }); },
  };
  vm.createContext(ctx);
  vm.runInContext(mayListen + fn("startNativePTT") + fn("stopPTT") + fn("listenHandsFree"), ctx);
  return { ctx, seen, fire: (e) => onEvent(e) };
};

(async () => {
  // push-to-talk or dictation: the refusal is written in the thread, the turn ends
  let p = page();
  p.ctx.startNativePTT(true);
  await tick();
  p.fire({ type: "error", id: "s1", code: "microphonePermission" });
  assert.deepStrictEqual(p.seen.said, [["error", "tr(moteur:microphonePermission)"]]);
  assert.deepStrictEqual(p.seen.finished, [["", "mic"]]);
  assert.strictEqual(p.ctx.listenMode, null);

  // hands-free: the mode goes off and says why
  p = page();
  p.ctx.listenMode = "handsfree";
  p.ctx.listenHandsFree();
  await tick();
  p.fire({ type: "error", id: "s1", code: "speech-permission" });
  assert.strictEqual(p.ctx.listenMode, null);
  assert.deepStrictEqual(p.seen.modes[p.seen.modes.length - 1], ["off", "tr(moteur:speech-permission)"]);

  // hands-free, the engine does not start at all
  p = page(null);
  p.ctx.listenMode = "handsfree";
  p.ctx.listenHandsFree();
  await tick();
  assert.strictEqual(p.ctx.listenMode, null);
  assert.deepStrictEqual(p.seen.modes[p.seen.modes.length - 1], ["off", "tr(moteur:nativeSpeechUnavailable)"]);

  // with the browser's recognition at hand and the key still down, the turn goes on with it
  p = page("s1", function SR() {});
  p.ctx.startNativePTT(false);
  await tick();
  p.fire({ type: "error", id: "s1", code: "microphonePermission" });
  assert.deepStrictEqual(p.seen.said, [["error", "tr(moteur:microphonePermission)"]]);
  assert.deepStrictEqual(p.seen.restarted, [["chrome", false]]);
  assert.deepStrictEqual(p.seen.finished, []);

  // same, but the key went up before the refusal came (the system's prompt was on screen): nothing is started again,
  // or the browser's recognition would listen with no key to stop it
  p = page("s1", function SR() {});
  p.ctx.startNativePTT(false);
  await tick();
  p.ctx.stopPTT();
  assert.deepStrictEqual(p.seen.stopped, ["s1"]);
  p.fire({ type: "error", id: "s1", code: "microphonePermission" });
  assert.deepStrictEqual(p.seen.said, [["error", "tr(moteur:microphonePermission)"]]);
  assert.deepStrictEqual(p.seen.restarted, []);
  assert.deepStrictEqual(p.seen.finished, [["", "mic"]]);
  assert.strictEqual(p.ctx.listenMode, null);

  // and the next turn starts clean
  p.ctx.sttEngine = "apple";
  p.ctx.startNativePTT(false);
  await tick();
  p.fire({ type: "error", id: "s1", code: "microphonePermission" });
  assert.deepStrictEqual(p.seen.restarted, [["chrome", false]]);

  // the voice had to stay on this Mac (#846): the browser's recognition, which may send it out, never takes over
  for (const started of ["s1", null]) {
    p = page(started, function SR() {}, true);
    p.ctx.startNativePTT(false);
    await tick();
    if (started) p.fire({ type: "error", id: "s1", code: "nativeSpeechUnavailable" });
    assert.deepStrictEqual(p.seen.said, [["error", "tr(moteur:nativeSpeechUnavailable)"]]);
    assert.deepStrictEqual(p.seen.restarted, []);
    assert.deepStrictEqual(p.seen.finished, [["", "mic"]]);
    assert.strictEqual(p.ctx.sttEngine, "apple");

    p = page(started, function SR() { throw new Error("the browser listens"); }, true);
    p.ctx.listenMode = "handsfree";
    p.ctx.listenHandsFree();
    await tick();
    if (started) p.fire({ type: "error", id: "s1", code: "nativeSpeechUnavailable" });
    assert.strictEqual(p.ctx.listenMode, null);
    assert.strictEqual(p.ctx.sttEngine, "apple");
    assert.deepStrictEqual(p.seen.modes[p.seen.modes.length - 1], ["off", "tr(moteur:nativeSpeechUnavailable)"]);
  }

  // The browser's recognition opens on a Mac only once the server has said the voice may leave (#846), even when
  // the page believed so: its list may be old, or never read.
  const start = async (os, answer) => {
    const seen = { started: 0, again: 0, off: [] }, r = { start: () => { seen.started++; } };
    const ctx = { rec: r, listenMode: "ptt", sttEngine: "chrome", window: { NEMOS_OS: os, NemosSpeech: { place: async () => answer } } };
    vm.createContext(ctx);
    vm.runInContext(fn("startBrowserSpeech"), ctx);
    ctx.startBrowserSpeech(r, "ptt", () => { seen.again++; }, (e) => seen.off.push(e));
    const atOnce = seen.started;
    await tick();
    return { ...seen, atOnce, engine: ctx.sttEngine, mode: ctx.listenMode };
  };
  let s = await start("mac", "here");
  assert.deepStrictEqual([s.started, s.again, s.engine], [0, 1, "apple"]);
  s = await start("mac", "unknown");
  assert.deepStrictEqual([s.started, s.again, s.off, s.mode], [0, 0, ["Le serveur de Nemos ne répond pas."], null]);
  s = await start("mac", "free");
  assert.deepStrictEqual([s.atOnce, s.started], [0, 1]);
  s = await start("win", "here");   // elsewhere nothing is asked, it starts at once
  assert.deepStrictEqual([s.atOnce, s.started], [1, 1]);

  // every place that opens it for the dictation asks first: the Dialogue, the Assistant, the small sphere
  const src = (f) => fs.readFileSync(path.join(__dirname, "..", "public", f), "utf8");
  for (const f of ["startPTT", "listenHandsFree"]) assert.ok(fn(f).includes("startBrowserSpeech(r, "), f);
  const cut = (text, a, z) => { const i = text.indexOf(a), j = text.indexOf(z, i); assert.ok(i >= 0 && j > i, a); return text.slice(i, j + z.length); };
  const opened = async (n = 5) => { for (let i = 0; i < n; i++) await tick(); };

  // a pause in the same dictation opens it again: asked again too, and what was said is written once
  const pause = async (os, then, act = () => {}) => {
    const seen = { made: [], written: [], said: [] };
    let answer = null;
    const places = [Promise.resolve("free"), new Promise((ok) => { answer = ok; })];
    const ctx = {
      rec: null, nativeSession: "", pttReleased: false, listenMode: null, busy: false, sttEngine: "chrome", sttFallback: false, chromeDownUntil: 0, SPEECH_LOCALE: "fr-FR", pttBuffer: "", pttInterim: "", pttDictate: false, pttClip: false,
      // as the real one: stop() after the end does nothing, and gives no second onend
      SR: function () { this.starts = 0; this.start = () => { this.starts++; }; this.stop = () => {}; seen.made.push(this); },
      window: { NEMOS_OS: os, NemosSpeech: { place: () => places.shift() } },
      useClip: () => false, stopSpeaking() {}, setMode() {}, addMsg: (_, m) => seen.said.push(m), pttStatus: () => "", whenVisible: (f) => f(), startNativePTT: () => assert.fail("starts over"),
    };
    ctx.stopRecognition = () => { ctx.rec = null; };
    ctx.finishPTT = () => { seen.written.push(ctx.pttBuffer); ctx.pttBuffer = ""; };
    vm.createContext(ctx);
    vm.runInContext(fn("startBrowserSpeech") + fn("startPTT") + fn("stopPTT"), ctx);
    ctx.startPTT(true);
    await opened();
    ctx.pttBuffer = "déjà dit";
    seen.made[0].onend();
    const atOnce = seen.made[0].starts;
    act(ctx);
    answer(then);
    await opened();
    return [seen.made.length, seen.made[0].starts, atOnce, seen.written, seen.said.length, ctx.listenMode];
  };
  assert.deepStrictEqual(await pause("mac", "free"), [1, 2, 1, [], 0, "ptt"]);
  assert.deepStrictEqual(await pause("mac", "here"), [1, 1, 1, ["déjà dit"], 0, null]);
  assert.deepStrictEqual(await pause("mac", "unknown"), [1, 1, 1, ["déjà dit"], 1, null]);
  assert.deepStrictEqual(await pause("win", "here"), [1, 2, 2, [], 0, "ptt"]);
  for (const then of ["free", "here", "unknown"])   // the key goes up before the answer
    assert.deepStrictEqual(await pause("mac", then, (ctx) => ctx.stopPTT()), [1, 1, 1, ["déjà dit"], 0, null]);

  // native-speech.js missing on a Mac: nothing listens
  {
    const seen = { started: 0, off: 0 }, r = { start: () => { seen.started++; } };
    const ctx = { rec: r, listenMode: "ptt", window: { NEMOS_OS: "mac" } };
    vm.createContext(ctx);
    vm.runInContext(fn("startBrowserSpeech"), ctx);
    ctx.startBrowserSpeech(r, "ptt", () => assert.fail("listens"), () => { seen.off++; });
    await opened();
    assert.deepStrictEqual(seen, { started: 0, off: 1 });
  }

  // the Assistant's microphone
  const assistant = async ({ os = "mac", place, engine = "chrome", stays = false, script = true }) => {
    const seen = { listening: 0, asked: 0 }, meta = { textContent: "" };
    let click = null;
    const mic = { classList: { add() {}, remove() {} }, addEventListener: (_, f) => { click = f; }, click: () => { assert.ok(seen.asked < 5, "loops"); click(); } };
    const NemosSpeech = { engine: async () => engine, place: async () => place, staysHere: () => stays, subscribe: () => () => {}, message: (c) => c, start: async () => { seen.asked++; throw new Error("no answer"); } };
    const ctx = { $: (id) => (id === "asst-mic" ? mic : meta), SR: function () { this.start = () => { seen.listening++; }; this.stop = () => {}; }, T: (x) => x, talk: null, starting: false, liveOn: false, input: {}, saveDraft() {}, ask() {}, startLive() {}, window: { NEMOS_OS: os, ...(script ? { NemosSpeech } : {}) } };
    vm.createContext(ctx);
    vm.runInContext('let rec = null, nativeId = "", nativeUnsubscribe = null, forceChrome = false;' + cut(src("assistant-ui.js"), '$("asst-mic").addEventListener("click", async () => {', "\n  });"), ctx);
    click();
    await opened(20);
    return [seen.listening, seen.asked, !!meta.textContent];
  };
  assert.deepStrictEqual(await assistant({ place: "here" }), [0, 0, true]);
  assert.deepStrictEqual(await assistant({ place: "unknown" }), [0, 0, true]);
  assert.deepStrictEqual(await assistant({ place: "free" }), [1, 0, false]);
  assert.deepStrictEqual(await assistant({ script: false }), [0, 0, true]);
  assert.deepStrictEqual(await assistant({ engine: "apple", place: "here", stays: true }), [0, 1, true]);
  assert.deepStrictEqual(await assistant({ os: "win", engine: "windows", place: "free" }), [1, 1, false]);   // once, no loop

  // the small sphere, with what it knew ("chrome" or a model of the list) before the setting
  const sphere = async (platform, engine, reply) => {
    const seen = [];
    const ctx = {
      navigator: { platform }, AbortSignal, SR: function () {}, window: { SPEECH_LOCALE: "fr-FR" }, known: { live: false, engine }, choice: async () => ({}),
      fetch: async () => { if (!reply) throw new Error("no server"); return { ok: reply[0] === 200, json: async () => reply[1] }; },
      openSystem: () => seen.push("system"), openBrowser: () => seen.push("browser"), openClip: () => seen.push("clip"), openLive() {},
    };
    vm.createContext(ctx);
    vm.runInContext(cut(src("voice.js"), "async function voicePlace()", "\n  }\n") + cut(src("voice.js"), "async function open(io, hold)", "\n  }\n"), ctx);
    await ctx.open({ alive: () => true, fail: () => seen.push("said") }, true);
    return seen.join();
  };
  for (const [engine, other] of [["chrome", "browser"], ["mistral", "clip"]]) {
    assert.strictEqual(await sphere("MacIntel", engine, [200, { here: true }]), "system");
    assert.strictEqual(await sphere("MacIntel", engine, [200, { here: false }]), other);
    assert.strictEqual(await sphere("MacIntel", engine, [500, {}]), "said");
    assert.strictEqual(await sphere("MacIntel", engine, null), "said");
    assert.strictEqual(await sphere("Win32", engine, null), other);
  }
  // held keys, a pause: the sphere asks again as well, and a release meanwhile opens nothing
  for (const [place, release, opens] of [["here", false, 1], ["free", false, 2], ["free", true, 1]]) {
    const made = [], done = [];
    let up = null;
    const ctx = { window: {}, SR: function () { this.start = this.stop = () => {}; made.push(this); }, voicePlace: async () => place, micMessage: String, openClip() {} };
    vm.createContext(ctx);
    vm.runInContext(cut(src("voice.js"), "function openBrowser(io, hold)", "\n  }\n"), ctx);
    ctx.openBrowser({ alive: () => true, on: (f) => { up = f; }, words() {}, done: (t) => done.push(t), fail() {} }, true);
    made[0].onresult({ resultIndex: 0, results: [Object.assign([{ transcript: "déjà dit" }], { isFinal: true })] });
    made[0].onend();
    if (release) up();
    await opened();
    assert.deepStrictEqual([made.length, done], [opens, opens === 1 ? ["déjà dit"] : []]);
  }
  // and loads native-speech.js once: a second copy would forget the session of the first
  {
    const added = [];
    const ctx = { window: {}, el: () => ({}), document: { head: { append: (s) => added.push(s) } } };
    vm.createContext(ctx);
    vm.runInContext(cut(src("voice.js"), "let speechLoad = null;", "}));\n") + "systemSpeech(); systemSpeech();", ctx);
    assert.strictEqual(added.length, 1);
  }

  // native-speech.js itself: what the server says, and no answer at all
  const speech = (platform, reply) => {
    const ctx = {
      navigator: { platform }, AbortSignal, setTimeout() {}, EventSource: function () {},
      window: { addEventListener() {}, SPEECH_LOCALE: "fr-FR" },
      fetch: async () => { if (!reply) throw new Error("no server"); return { ok: reply[0] === 200, json: async () => reply[1] }; },
    };
    vm.createContext(ctx);
    vm.runInContext(src("native-speech.js"), ctx);
    return ctx.window.NemosSpeech;
  };
  assert.strictEqual(await speech("MacIntel", [200, { here: true }]).place(), "here");
  assert.strictEqual(await speech("MacIntel", [200, { here: false }]).place(), "free");
  assert.strictEqual(await speech("MacIntel", [404, {}]).place(), "unknown");
  assert.strictEqual(await speech("MacIntel", null).place(), "unknown");
  assert.strictEqual(await speech("Win32", null).place(), "free");
  for (const [platform, reply, stays] of [
    ["MacIntel", null, true], ["Win32", null, false], ["MacIntel", [503, { onDevice: false }], false],
    ["MacIntel", [503, { onDevice: true }], true], ["MacIntel", [403, {}], true], ["MacIntel", [200, { id: "a", onDevice: false }], false],
  ]) {
    const n = speech(platform, reply);
    await n.start("dictation").catch(() => {});
    assert.strictEqual(n.staysHere(), stays, platform + " " + JSON.stringify(reply));
  }

  console.log("native-speech-error: ok");
})().catch((e) => { console.error(e); process.exit(1); });
