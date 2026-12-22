// Plain node check of #625 (session D): Jarvis speaks with the "Pour te parler" list through POST /api/tts, and falls
// back to the system voice whenever the API cannot read the answer; the Assistant writes the words live when the
// engine says it can. Run: node test/page-voice-live.js
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const pub = path.join(__dirname, "..", "public");
const app = fs.readFileSync(path.join(pub, "app.js"), "utf8").replace(/\r\n/g, "\n");
const asst = fs.readFileSync(path.join(pub, "assistant-ui.js"), "utf8").replace(/\r\n/g, "\n");

// speak() and speakApi() of app.js, run with a fake page
const from = app.indexOf("let apiAudio = null, speakTurn = 0;");
const to = app.indexOf("function speakSystem(");
assert.ok(from > 0 && to > from, "app.js: speak() goes through speakApi() before speakSystem()");
const code = app.slice(from, to);

function page(answer) {
  const ctx = {
    speakOn: true, SPEECH_LOCALE: "fr-FR", hushed: false, speakingNow: false, endSpeech: null,
    sphere: { kick() {} }, console: { warn() {} }, calls: { system: 0, fetch: 0, played: 0 },
    setInterval: () => 1, clearInterval() {}, AbortSignal: { timeout: () => undefined },
    URL: { createObjectURL: () => "blob:1", revokeObjectURL() {} },
  };
  ctx.speakSystem = () => { ctx.calls.system++; return Promise.resolve(); };
  ctx.fetch = async (url, opts) => {
    ctx.calls.fetch++;
    assert.strictEqual(url, "/api/tts");
    assert.strictEqual(JSON.parse(opts.body).language, "fr-FR");
    return answer();
  };
  ctx.Audio = function () {
    const a = this;
    a.paused = false;
    a.pause = () => { a.paused = true; };
    a.play = () => {
      if (answer.unplayable) return Promise.reject(new Error("no codec"));
      ctx.calls.played++;
      setTimeout(() => a.onended(), 0);
      return Promise.resolve();
    };
  };
  vm.createContext(ctx);
  vm.runInContext(code + "\nthis.speak = speak;", ctx);
  return ctx;
}
const json = (status, body) => () => ({ ok: status < 300, status, headers: { get: () => "application/json; charset=utf-8" }, json: async () => body });
const audio = () => ({ ok: true, status: 200, headers: { get: () => "audio/mpeg" }, blob: async () => ({}) });

(async () => {
  // the system voice heads the list
  let p = page(json(200, { system: true }));
  await p.speak("Bonjour");
  assert.deepStrictEqual([p.calls.fetch, p.calls.system], [1, 1]);
  // every model failed: the answer is still read, by the system
  p = page(json(502, { error: "Le service de voix ne répond pas", system: true }));
  await p.speak("Bonjour");
  assert.strictEqual(p.calls.system, 1);
  // Jarvis is not running
  p = page(() => { throw new Error("offline"); });
  await p.speak("Bonjour");
  assert.strictEqual(p.calls.system, 1);
  // a model answered: its audio is played, the system stays silent
  p = page(audio);
  await p.speak("Bonjour");
  assert.deepStrictEqual([p.calls.played, p.calls.system], [1, 0]);
  // audio the webview cannot play: the system reads it
  const bad = () => audio();
  bad.unplayable = true;
  p = page(bad);
  await p.speak("Bonjour");
  assert.strictEqual(p.calls.system, 1);
  // trying an agent's own system voice never asks the API
  p = page(audio);
  await p.speak("Bonjour", true, "Microsoft Paul");
  assert.deepStrictEqual([p.calls.fetch, p.calls.system], [0, 1]);
  // muted: nothing at all
  p = page(audio);
  p.speakOn = false;
  vm.runInContext("speakOn = false", p);
  await p.speak("Bonjour");
  assert.deepStrictEqual([p.calls.fetch, p.calls.system], [0, 0]);

  // the Assistant: live only when the engine says so, and the usual recognition otherwise
  assert.ok(/liveOn = !!o\.live/.test(asst), "assistant-ui.js reads `live` from /api/assistant/options");
  for (const route of ["/api/live/start", "/api/live/audio?id=", "/api/live/stop?id="]) assert.ok(asst.includes(route), "assistant-ui.js uses " + route);
  assert.ok(/if \(liveOn && !rec\)/.test(asst) && /if \(on\) return;/.test(asst), "the live falls back to the usual recognition");
  assert.ok(!/Intelligence artificielle/.test(asst), "the settings section is « Choix des modèles » now");
  console.log("page-voice-live: ok");
})().catch((e) => { console.error(e); process.exit(1); });
