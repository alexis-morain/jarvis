// Plain node check of "Modifier" and "Refaire" in the Dialogue (public/app.js), run on the real functions with a fake page.
// The old question and its answer used to leave the conversation, and the disk, before the new answer was there: an AI
// that failed, or an answer stopped, lost them for good (#797).
// Run: node test/edit-keeps-exchange.js
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const app = fs.readFileSync(path.join(__dirname, "..", "public", "app.js"), "utf8");
const cut = (from, to) => { const i = app.indexOf(from), j = app.indexOf(to, i); assert.ok(i >= 0 && j > i, "found in app.js: " + from); return app.slice(i, j); };
const src = [
  cut("let editing = null;", "\nfunction markLast("),
  cut("const DROPPED_DID", "\n// except: the name of a model"),
  cut("function startEdit(", "\n// The conversation's title"),
  cut("let saveTimer = null", "\nasync function loadCurrentSession("),
  cut("let thinking = null", "\n// With a note or a field of the page as target"),
].join("\n");

// a thread of nodes, as much of the DOM as these functions use
class Thread {
  constructor() { this.list = []; }
  get firstChild() { return this.list[0] || null; }
  append(...nodes) { for (const n of nodes) { n.up = this; this.list.push(n); } }
  appendChild(n) { this.append(n); }
}
const node = (text, cls = "") => ({
  text, up: null, matches: (s) => s.split(", ").includes(cls), append() {},
  get isConnected() { return !!this.up; },
  get nextSibling() { return this.up ? this.up.list[this.up.list.indexOf(this) + 1] || null : null; },
  get previousSibling() { return this.up ? this.up.list[this.up.list.indexOf(this) - 1] || null : null; },
  remove() { if (this.up) this.up.list.splice(this.up.list.indexOf(this), 1); this.up = null; },
});

function page(texts, answer) {
  const logEl = new Thread(), disk = { a: texts.slice() }, sent = [], retries = [], timers = [], store = {};
  const box = { value: "", focus() {} }, hint = { hidden: true };
  const ctx = {
    logEl, busy: false, session: { id: "a", messages: [] }, nodeOf: new WeakMap(), sentOf: new WeakMap(), namedAgent: "", agentPicker: null,
    listenMode: "", console, JSON, Date, AbortController, encodeURIComponent,
    localStorage: { setItem: (k, v) => { store[k] = v; }, removeItem: (k) => { delete store[k]; }, getItem: (k) => store[k] },
    $: (id) => (id === "text-input" ? box : hint),
    setTimeout: (fn, ms) => { if (ms === 300) timers.push(fn); return timers.length; },
    clearTimeout: () => {},
    document: { dispatchEvent() {} }, CustomEvent: class {},
    addMsg: (role, text, _l, _v, _a, m) => { const n = node(text, ".msg." + role); logEl.append(n); if (m) ctx.nodeOf.set(m, n); return n; },
    setTitle() {}, markLast() {}, stopRecognition() {}, setMode() {}, idle() {}, listenHandsFree() {}, leaveEdit() {}, closeCompare() {},
    speak: async () => {}, isScreenRequest: () => false, isNewSessionCommand: () => false, normalize: (t) => t, addAiSettingsLink() {},
    historyForModel: () => ctx.session.messages.map((m) => m.text),
    say: async (text) => { ctx.pushMsg("assistant", text); },
    renderSession() { for (const n of logEl.list.slice()) n.remove(); for (const m of ctx.session.messages) ctx.addMsg(m.role, m.text, logEl, "", "", m); },
    window: {
      VoiceWords: { isYes: () => false },
      TurnUI: { listen: () => ({ id: "t", close() {} }), noAnswer: () => "pas de réponse", stepsBox: () => null, follow() {},
        linkBtn: (label, on) => { retries.push(on); return { classList: { add() {} } }; } },
    },
    fetch: async (url, o) => {
      const id = url.split("/").pop();
      if (url.startsWith("/api/sessions/")) { if (o.method === "PUT") disk.a = JSON.parse(o.body).messages.map((m) => m.text); else delete disk[id.split("?")[0]]; return { ok: true }; }
      sent.push(JSON.parse(o.body).history);
      return answer(ctx);
    },
  };
  vm.createContext(ctx);
  vm.runInContext(src + "\nthis.pushMsg = pushMsg; this.edit = (t) => { startEdit(lastQuestion()); $('text-input').value = ''; return handleUserText(t); }; this.again = () => redo(lastQuestion()); this.isEditing = () => editing; this.pause = pauseNemos;", ctx);
  texts.forEach((t, i) => { const m = { role: i % 2 ? "assistant" : "user", text: t }; ctx.session.messages.push(m); ctx.addMsg(m.role, t, logEl, "", "", m); });
  ctx.isSpeaking = () => false;
  const elapse = () => { for (const fn of timers.splice(0)) fn(); };
  return { thread: logEl, ctx, disk, sent, box, hint, retries, store, elapse, texts: () => ctx.session.messages.map((m) => m.text), shown: () => logEl.list.map((n) => n.text) };
}
const later = () => new Promise((ok) => setTimeout(ok, 5));
const ok = () => ({ json: async () => ({ text: "R2" }) });
const failed = () => ({ json: async () => ({ error: "panne" }) });
const same = (a, b, why = "") => assert.deepStrictEqual(JSON.parse(JSON.stringify(a)), b, `${why} ${JSON.stringify(a)} != ${JSON.stringify(b)}`);

(async () => {
  for (const before of [["Q1", "R1"], ["Q0", "R0", "Q1", "R1"]]) {
    const head = before.slice(0, -2);
    // the AI fails: the old exchange is still there, on the screen and on the disk, and the new question is in the box
    let p = page(before, failed);
    await p.ctx.edit("Q1 bis"); p.elapse(); await later();
    same(p.sent[0], [...head, "Q1 bis"], "the AI is asked the new question without the old exchange");
    same(p.texts(), before);
    same(p.shown(), [...before, "panne"]);
    same(p.disk.a, before);
    assert.strictEqual(p.box.value, "Q1 bis");
    assert.ok(p.ctx.isEditing() && !p.hint.hidden, "sending it again still replaces the old question");
    // "Réessayer", and this time it answers: the new exchange takes the place of the old one
    const fetched = p.ctx.fetch;
    p.ctx.fetch = async (url, o) => (url === "/api/chat" ? ok() : fetched(url, o));
    p.retries[p.retries.length - 1](); await later(); p.elapse(); await later();
    same(p.texts(), [...head, "Q1 bis", "R2"]);
    same(p.disk.a, [...head, "Q1 bis", "R2"]);
    assert.strictEqual(p.box.value, "");

    // "Réessayer", then the answer is stopped: the new question is in the box again
    p = page(before, failed);
    await p.ctx.edit("Q1 bis"); await later();
    p.ctx.fetch = async (url, o) => { if (url === "/api/chat") { p.ctx.pause(); throw new Error("aborted"); } return fetched(url, o); };
    p.retries[p.retries.length - 1](); await later();
    same(p.texts(), before);
    assert.strictEqual(p.box.value, "Q1 bis"); assert.ok(p.ctx.isEditing());

    // the answer is stopped
    p = page(before, (ctx) => { ctx.pause(); throw new Error("aborted"); });
    await p.ctx.edit("Q1 bis"); p.elapse(); await later();
    same(p.texts(), before); same(p.disk.a, before);
    assert.strictEqual(p.box.value, "Q1 bis");

    // "Refaire" that fails: nothing is put in the box
    p = page(before, failed);
    p.ctx.again(); await later(); p.elapse(); await later();
    same(p.texts(), before); same(p.disk.a, before);
    assert.strictEqual(p.box.value, "");
    assert.ok(!p.ctx.isEditing());

    // while the AI thinks, the file keeps the old exchange, and the new question survives a page that closes
    let during;
    p = page(before, () => { p.elapse(); during = { disk: p.disk.a, draft: p.store["nemos.draft"] }; return ok(); });
    await p.ctx.edit("Q1 bis"); p.elapse(); await later();
    same(during, { disk: before, draft: "Q1 bis" });
    same(p.texts(), [...head, "Q1 bis", "R2"]); same(p.shown(), [...head, "Q1 bis", "R2"]); same(p.disk.a, [...head, "Q1 bis", "R2"]);
    assert.strictEqual(p.store["nemos.draft"], undefined);

    // the thread was drawn again meanwhile
    p = page(before, (ctx) => { ctx.renderSession(); return failed(); });
    await p.ctx.edit("Q1 bis"); await later();
    same(p.texts(), before); same(p.shown(), [...before, "panne"]);

    // something else was typed meanwhile: it stays, and is not taken for the new version
    p = page(before, () => { p.box.value = "autre"; return failed(); });
    await p.ctx.edit("Q1 bis"); await later();
    assert.strictEqual(p.box.value, "autre"); assert.ok(!p.ctx.isEditing());
  }
  // the conversation went on after the failure: an old "Réessayer" asks again at the end, and takes nothing away
  for (const change of [(c) => c.again(), (c) => c.edit("Q1 bis")]) {
    const o = page(["Q1", "R1"], failed), fetched = o.ctx.fetch;
    change(o.ctx); await later();
    const old = o.retries[o.retries.length - 1];
    o.box.value = ""; o.ctx.stopEdit();
    o.ctx.fetch = async (url, x) => (url === "/api/chat" ? ok() : fetched(url, x));
    await o.ctx.handleUserText("Q2"); await later();
    old(); await later(); o.elapse(); await later();
    same(o.texts().slice(0, 4), ["Q1", "R1", "Q2", "R2"]); same(o.disk.a, o.texts());
    assert.strictEqual(o.texts().length, 6);
  }
  // an answer that cannot be read: the exchange and the new question are back all the same
  let x = page(["Q1", "R1"], () => ({ json: async () => null }));
  await x.ctx.edit("Q1 bis").catch(() => {}); await later();
  same(x.texts(), ["Q1", "R1"]); assert.strictEqual(x.box.value, "Q1 bis"); assert.ok(x.ctx.isEditing());
  // another conversation opened meanwhile: nothing there is being edited
  x = page(["Q1", "R1"], (ctx) => { ctx.session = { id: "b", messages: [{ role: "user", text: "B" }, { role: "assistant", text: "RB" }] }; return failed(); });
  await x.ctx.edit("Q1 bis"); await later();
  same(x.texts(), ["B", "RB"]); assert.ok(!x.ctx.isEditing()); assert.strictEqual(x.box.value, "Q1 bis");
  // hands-free: the next words spoken must not replace the old exchange
  x = page(["Q1", "R1"], failed); x.ctx.listenMode = "handsfree";
  await x.ctx.edit("Q1 bis"); await later();
  assert.ok(!x.ctx.isEditing()); assert.strictEqual(x.box.value, "Q1 bis");
  // sent again from the box, it fails again: one error is shown, not two
  let f = page(["Q1", "R1"], failed);
  await f.ctx.edit("Q1 bis"); await later();
  f.box.value = ""; f.ctx.handleUserText("Q1 ter"); await later();
  same(f.shown(), ["Q1", "R1", "panne"]);
  assert.strictEqual(f.box.value, "Q1 ter");
  // the failed answer had already done something: its card leaves with it, the page says it is not undone
  f = page(["Q1", "R1"], (ctx) => { f.thread.append(node("fait", ".tool-card.done")); return failed(ctx); });
  await f.ctx.edit("Q1 bis"); await later();
  assert.ok(f.shown().length === 4 && f.shown()[2].startsWith("— Échange annulé"), JSON.stringify(f.shown()));
  // a question without an answer has nothing to keep: the new one takes its place, as before
  const p = page(["Q0", "R0", "Q1"], failed);
  await p.ctx.edit("Q1 bis"); p.elapse(); await later();
  same(p.texts(), ["Q0", "R0", "Q1 bis"]);
  console.log("edit-keeps-exchange: ok");
})().catch((e) => { console.error(e); process.exit(1); });
