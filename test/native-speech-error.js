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

// The two functions as the page has them, with only what they touch around them. No SpeechRecognition here (SR), as
// in the app's window on Mac and Linux: nothing to fall back to.
const tick = () => new Promise((r) => setImmediate(r));
const page = (started = "s1") => {
  const seen = { said: [], modes: [], finished: [] };
  let onEvent = null;
  const ctx = {
    window: { tr: (s) => "tr(" + s + ")", NemosSpeech: { message: (code) => "moteur:" + code } },
    SR: undefined, sttEngine: "apple", nativeSession: "", listenMode: null, busy: false,
    continuousDictation: false, pttBuffer: "", pttInterim: "", pttDictate: false, pttClip: false,
    interimEl: { textContent: "" }, sphere: { kick() {} },
    stopSpeaking() {}, stopRecognition() {}, nativeSpeechFinish() {}, relayLevel() {}, startPTT() {},
    nativeSpeechStop() { ctx.nativeSession = ""; },
    dictatingToApp: () => false, pttStatus: () => "",
    setMode: (mode, text) => seen.modes.push([mode, text]),
    addMsg: (kind, text) => seen.said.push([kind, text]),
    finishPTT: (...a) => seen.finished.push(a),
    // like the page's: the session is known once the engine has answered
    nativeSpeechStart: (mode, f) => { onEvent = f; return Promise.resolve(started).then((id) => { ctx.nativeSession = id || ""; return id; }); },
  };
  vm.createContext(ctx);
  vm.runInContext(fn("startNativePTT") + fn("listenHandsFree"), ctx);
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

  console.log("native-speech-error: ok");
})().catch((e) => { console.error(e); process.exit(1); });
