// Plain node check of the Dialogue's saving (public/app.js), run on the real functions with a fake page.
// persist() waits 300 ms before writing. It used to write "the current session" when the delay ended: after
// opening another conversation in between, the one just opened was written again (it went back to the top of the
// list) and the last change of the one left was lost.
// Run: node test/session-switch.js
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const app = fs.readFileSync(path.join(__dirname, "..", "public", "app.js"), "utf8");
const cut = (from, to) => { const i = app.indexOf(from), j = app.indexOf(to, i); assert.ok(i >= 0 && j > i, "found in app.js: " + from); return app.slice(i, j); };
const src = cut("let saveTimer = null", "\nfunction pushMsg(");

const puts = [];
const timers = [];
const ctx = {
  session: { id: "a", messages: [{ role: "user", text: "one" }] },
  localStorage: { setItem() {} },
  window: {},
  encodeURIComponent,
  JSON,
  fetch: (url, o) => { puts.push({ url, body: JSON.parse(o.body) }); return Promise.resolve(); },
  setTimeout: (fn) => { timers.push(fn); return timers.length; },
  clearTimeout: (n) => { if (n) timers[n - 1] = null; },
};
vm.runInNewContext(src + "\nthis.persist = persist; this.writeNow = writeNow;", ctx);
const elapse = () => { for (const fn of timers.splice(0)) if (fn) fn(); };

// a change, then another conversation opens before the delay ends
ctx.persist();
ctx.writeNow();   // what openDialog() does before loading the other one
ctx.session = { id: "b", messages: [{ role: "user", text: "two" }] };
elapse();
assert.deepStrictEqual(puts.map((p) => p.url), ["/api/sessions/a"], "the conversation left is written, the one opened is not");
assert.strictEqual(puts[0].body.messages[0].text, "one");

// nothing changed: opening a conversation writes nothing
puts.length = 0;
ctx.writeNow();
elapse();
assert.deepStrictEqual(puts, [], "a conversation only read is not written again");

// two changes in a row are one write, and a change in another conversation does not cancel the first one's
ctx.persist(); ctx.persist();
ctx.session = { id: "c", messages: [{ role: "user", text: "three" }] };
ctx.persist();
elapse();
assert.deepStrictEqual(puts.map((p) => p.url), ["/api/sessions/b", "/api/sessions/c"]);

// a question being edited stays in its conversation
assert.ok(/async function openDialog\(id\) \{[^}]*writeNow\(\);/.test(app), "openDialog() writes what is pending");
assert.ok(!/async function openDialog\(id\) \{[^}]*leaveEdit\(\);/.test(app), "openDialog() does not end the edit before it knows the other conversation opens");
// two conversations asked for almost at once: the one asked last is shown, whichever answer comes back last
(async () => {
  const load = cut("async function loadCurrentSession()", "\nlet voice");
  for (const order of [["c", "b"], ["b", "c"]]) {
    const waiting = {};
    let current = "";
    const page = {
      session: { id: "a", messages: [] },
      shown: [],
      localStorage: { getItem: () => current },
      leaveEdit() {},
      encodeURIComponent,
      fetch: (url) => new Promise((done) => { waiting[url.split("/").pop()] = done; }),
    };
    page.renderSession = () => page.shown.push(page.session.id);
    vm.runInNewContext(load + "\nthis.loadCurrentSession = loadCurrentSession;", page);
    current = "b";
    const first = page.loadCurrentSession();
    current = "c";
    const second = page.loadCurrentSession();
    for (const id of order) {
      waiting[id]({ ok: true, json: async () => ({ id, messages: [] }) });
      await new Promise((later) => setImmediate(later));   // this answer is fully handled before the next one arrives
    }
    await Promise.all([first, second]);
    assert.strictEqual(page.session.id, "c", "answers in the order " + order + ": the conversation asked last is the current one");
    assert.strictEqual(page.shown[page.shown.length - 1], "c", "answers in the order " + order + ": the conversation asked last is shown");
  }
  // the same conversation is read again ("Agrandir" in the Assistant, which has just written it) while a change waits here:
  // what the server holds is what is shown, and the older copy of this page is not written over it
  {
    const written = [], later = [];
    const page = {
      session: { id: "a", messages: [{ role: "user", text: "typed here" }] },
      localStorage: { setItem() {}, getItem: () => "a" },
      window: {},
      encodeURIComponent,
      JSON,
      renderSession() {},
      leaveEdit() {},
      fetch: (url, o) => {
        if (o) { written.push(JSON.parse(o.body).messages.map((m) => m.text)); return Promise.resolve(); }
        return Promise.resolve({ ok: true, json: async () => ({ id: "a", messages: [{ role: "user", text: "from the assistant" }] }) });
      },
      setTimeout: (fn) => { later.push(fn); return later.length; },
      clearTimeout: (n) => { if (n) later[n - 1] = null; },
    };
    vm.runInNewContext(src + load + "\nthis.persist = persist; this.loadCurrentSession = loadCurrentSession;", page);
    page.persist();
    await page.loadCurrentSession();
    for (const fn of later.splice(0)) if (fn) fn();
    assert.strictEqual(page.session.messages[0].text, "from the assistant");
    for (const texts of written) assert.deepStrictEqual(texts, ["from the assistant"], "the copy read again is not replaced by the older one of this page");
  }
  // the edit ends when the other conversation is there, not before: one that does not open (the server refuses, or
  // does not answer) leaves the page on the first one, with its question still being edited
  for (const [answer, left] of [[{ ok: false }, 0], [null, 0], [{ ok: true, json: async () => ({ id: "b", messages: [] }) }, 1]]) {
    const page = {
      session: { id: "a", messages: [] },
      ended: 0,
      endedIn: "",
      localStorage: { getItem: () => "b" },
      encodeURIComponent,
      renderSession() {},
      fetch: () => (answer ? Promise.resolve(answer) : Promise.reject(new Error("no answer"))),
    };
    page.leaveEdit = () => { page.ended++; page.endedIn = page.session.id; };
    vm.runInNewContext(load + "\nthis.loadCurrentSession = loadCurrentSession;", page);
    await page.loadCurrentSession();
    assert.strictEqual(page.ended, left, left ? "the other conversation opens: the edit ends" : "the other conversation does not open: the question stays being edited");
    if (left) assert.strictEqual(page.endedIn, "a", "and it ends before the other conversation takes its place");
    assert.strictEqual(page.session.id, left ? "b" : "a");
  }
  // the same conversation read again (the Assistant has written it) is not another one: the edit goes on, as before
  {
    const page = { session: { id: "a", messages: [] }, ended: 0, localStorage: { getItem: () => "a" }, encodeURIComponent, renderSession() {},
      fetch: () => Promise.resolve({ ok: true, json: async () => ({ id: "a", messages: [] }) }) };
    page.leaveEdit = () => { page.ended++; };
    vm.runInNewContext(load + "\nthis.loadCurrentSession = loadCurrentSession;", page);
    await page.loadCurrentSession();
    assert.strictEqual(page.ended, 0);
  }
  // what the server does not keep (refused, too long, not answering) stays to be written, and is said once
  for (const refused of [{ ok: false, status: 413 }, { ok: true, json: async () => ({ ok: false }) }, null]) {
    const sent = [], later = [], said = [];
    let answer = refused;
    const page = {
      session: { id: "a", messages: [{ role: "user", text: "one" }] },
      aside: null,
      localStorage: { setItem() {} },
      window: {},
      logEl: {},
      addMsg: (role, text) => said.push(role + ": " + text),
      encodeURIComponent,
      JSON,
      fetch: (url, o) => { sent.push(url.split("/").pop() + ":" + JSON.parse(o.body).messages.length); return answer ? Promise.resolve(answer) : Promise.reject(new Error("no answer")); },
      setTimeout: (fn) => { later.push(fn); return later.length; },
      clearTimeout: (n) => { if (n) later[n - 1] = null; },
    };
    vm.runInNewContext(src + "\nthis.persist = persist; this.writeNow = writeNow;", page);
    const wait = async () => { for (const fn of later.splice(0)) if (fn) fn(); await new Promise((done) => setImmediate(done)); };
    const a = page.session;
    page.persist(); await wait();
    a.messages.push({ role: "assistant", text: "two" });
    page.persist(); await wait();
    assert.deepStrictEqual(sent, ["a:1", "a:2"]);
    assert.strictEqual(said.length, 1, "said once: " + said);
    // the disk has room again: the next change, in another conversation, writes the first one too
    answer = { ok: true, json: async () => ({ ok: true }) };
    page.session = { id: "b", messages: [{ role: "user", text: "three" }] };
    sent.length = 0;
    page.persist(); await wait();
    assert.deepStrictEqual(sent.sort(), ["a:2", "b:1"], "the conversation that was not kept is written again");
    sent.length = 0;
    page.persist(); await wait();
    assert.deepStrictEqual(sent, ["b:1"], "and only until it is kept");
  }
  // opened again, a conversation the server could not write is the one of this page, not its older copy
  {
    const page = { busy: false, session: { id: "b", messages: [] }, aside: null, localStorage: { setItem() {}, getItem: () => "a" }, window: {}, encodeURIComponent, JSON,
      addMsg() {}, leaveEdit() {}, renderSession() {}, shrunk: () => false, handedOver: false, setTimeout: () => 0, clearTimeout() {},
      fetch: (url, o) => Promise.resolve(o ? { ok: false } : { ok: true, json: async () => ({ id: "a", messages: ["old"] }) }) };
    vm.runInNewContext(src + load + cut("async function openDialog(id)", "\nfunction startDialog(") + "\nthis.write = write; this.openDialog = openDialog;", page);
    page.write({ id: "a", messages: ["old", "new"] });
    await new Promise((done) => setImmediate(done));
    await page.openDialog("a");
    assert.strictEqual(page.session.messages.length, 2);
  }
  console.log("session-switch: ok");
})().catch((e) => { console.error(e); process.exit(1); });
