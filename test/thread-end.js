// Plain node check of the thread's end (public/turn-ui.js), run on the real code with a fake page.
// A conversation opened at its end stays there when what comes right after changes its height: the row of actions under
// the last question, the thread taking its place on the page, or the Dialogue shown after the thread was drawn hidden.
// It used to stop a few lines short, or at the very top when the app had opened on another view.
// Run: node test/thread-end.js
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const read = (f) => fs.readFileSync(path.join(__dirname, "..", "public", f), "utf8");
const observers = [];
const window = { ResizeObserver: class { constructor(fn) { this.fn = fn; } observe(box) { observers.push({ box, fn: this.fn }); } } };
const made = [];
const document = { createElement: () => { const e = { dataset: {}, classList: { add() {} }, addEventListener() {}, remove() { e.gone = true; } }; made.push(e); return e; } };
vm.runInNewContext(read("turn-ui.js"), { window, document, EventSource: function () {}, Math, JSON, String });
const { follow, keep } = window.TurnUI;
assert.strictEqual(typeof keep, "function", "TurnUI.keep: the thread stays at its end when its content changes height");

const thread = (scrollHeight, clientHeight, clientWidth = 590) => {
  const box = { scrollHeight, clientHeight, clientWidth, scrollTop: 0, added: [], on: {}, addEventListener(name, fn) { box.on[name] = fn; }, append(n) { box.added.push(n); } };
  return box;
};
const resized = (box) => { for (const o of observers) if (o.box === box) o.fn(); };

// the row of actions comes under the last question after the thread went to its end
{
  const box = thread(4257, 589);
  follow(box, true);
  assert.strictEqual(box.scrollTop, 4257);
  box.scrollHeight = 4280;
  keep(box);
  assert.strictEqual(box.scrollTop, 4280, "the thread stays at its end when a row is added under the last question");
  assert.deepStrictEqual(box.added, [], "and no « Nouveau message » is announced for it");
}

// the reader went up: nothing moves, and nothing is announced
{
  const box = thread(4257, 589);
  follow(box, true);
  box.scrollTop = 1200;
  box.on.scroll();
  box.scrollHeight = 4280;
  keep(box);
  resized(box);
  assert.strictEqual(box.scrollTop, 1200, "the thread does not move under a reader who went up");
  assert.deepStrictEqual(box.added, []);
}

// the reader went up a little (the thread still follows new messages that close): a row placed or a resize does not move it
{
  const box = thread(4257, 589);
  follow(box, true);
  box.scrollTop = 4257 - 589 - 60;
  box.on.scroll();
  box.scrollHeight = 4280;
  keep(box);
  assert.strictEqual(box.scrollTop, 4257 - 589 - 60, "a reader 60 px above the end is not brought down by the row of actions");
  box.clientHeight = 549;   // the question being typed takes three lines
  resized(box);
  assert.strictEqual(box.scrollTop, 4257 - 589 - 60, "nor by the thread getting smaller");
}

// at the end, the reader unfolds something under the last answer and reads it: typing does not move the thread
{
  const box = thread(4257, 589);
  follow(box, true);
  box.scrollTop = 4257 - 589;   // where the browser really puts it
  box.scrollHeight = 4257 + 741;   // « Ce qui a été envoyé » unfolded: no "scroll" for content added below
  box.clientHeight = 509;
  resized(box);
  assert.strictEqual(box.scrollTop, 4257 - 589, "what the reader unfolded is not skipped when the thread gets smaller");
  box.clientHeight = 489;
  resized(box);
  assert.strictEqual(box.scrollTop, 4257 - 589, "and still not at the next resize");
}

// at the end, the question being typed grows: the thread stays at its end
{
  const box = thread(4257, 589);
  follow(box, true);
  box.clientHeight = 509;
  resized(box);
  assert.strictEqual(box.scrollTop, 4257, "the end stays in view when the thread gets smaller");
}

// at the end, the window gets narrower: the text wraps, the thread stays at its end
{
  const box = thread(4257, 589);
  follow(box, true);
  box.clientWidth = 480; box.scrollHeight = 4900;
  resized(box);
  assert.strictEqual(box.scrollTop, 4900, "the end stays in view when the thread gets narrower");
}

// a thread never followed is left alone
keep(thread(100, 50));

// the thread was drawn while another view was shown: it goes to its end when it appears
{
  const box = thread(0, 0, 0);
  follow(box, true);
  box.scrollTop = 0;   // a hidden box keeps no position
  box.scrollHeight = 4280; box.clientHeight = 589; box.clientWidth = 590;
  resized(box);
  assert.strictEqual(box.scrollTop, 4280, "a thread drawn hidden is at its end when it is shown");
}

// the thread takes its place on the page (the orb shrinks once there is a conversation)
{
  const box = thread(3541, 120, 828);
  follow(box, true);
  box.scrollHeight = 3922; box.clientHeight = 589; box.clientWidth = 590;   // narrower too: the text wraps
  box.on.scroll();   // the "scroll" of the move just made arrives late, once the page has changed: it is not the reader going up
  resized(box);
  assert.strictEqual(box.scrollTop, 3922, "the thread is at its end once it has its final size");
}

// the Dialogue: the actions of the last exchange are placed, then the thread keeps its end
const app = read("app.js");
const mark = app.slice(app.indexOf("function markLast()"), app.indexOf("\n}\n", app.indexOf("function markLast()")));
assert.ok(/TurnUI\.keep\(logEl\)/.test(mark), "markLast() keeps the thread at its end");
console.log("thread-end: ok");
