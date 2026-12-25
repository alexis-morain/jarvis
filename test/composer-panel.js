// Plain node check of the Dialogue's small panel (length of the answers, model), run on the real code of public/app.js
// with a fake page. Escape closes it, like the other panels of the app; it used to stay open until a click elsewhere.
// The focus goes back to its button only when it was inside the panel: a question being typed keeps it.
// Run: node test/composer-panel.js
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const app = fs.readFileSync(path.join(__dirname, "..", "public", "app.js"), "utf8");
const from = app.indexOf("async function loadComposerPrefs()"), to = app.indexOf('document.querySelectorAll(\'input[name="clength"]\')');
assert.ok(from >= 0 && to > from, "the composer panel is found in app.js");

const node = (id) => {
  const on = {}, cls = new Set(), attrs = {};
  return { id, hidden: false, on, attrs, focused: 0,
    addEventListener(name, fn) { on[name] = fn; },
    setAttribute(k, v) { attrs[k] = v; },
    classList: { toggle(c, v) { if (v) cls.add(c); else cls.delete(c); }, remove(c) { cls.delete(c); }, contains: (c) => cls.has(c) },
    contains(n) { return !!n && n.inPanel === true; },
    focus() { this.focused++; } };
};
// where the focus is: in the panel, in the question being typed, in the settings panel, on a button elsewhere
const inSettings = (sel) => (sel === "#side-panel" ? {} : null);
const at = { panel: { inPanel: true, closest: () => null }, input: { closest: () => null }, settings: { closest: inSettings }, elsewhere: { closest: () => null } };
const nodes = { "composer-panel": node("composer-panel"), "composer-tune": node("composer-tune") };
nodes["composer-panel"].hidden = true;
let windowOpen = false;
const doc = { on: {}, activeElement: null, body: { closest: () => null }, addEventListener(name, fn, capture) { const k = capture ? name + "!" : name; (doc.on[k] = doc.on[k] || []).push(fn); }, querySelector: (q) => (windowOpen && /\.modal/.test(q) ? {} : null) };
let loads = 0;
vm.runInNewContext(app.slice(from, to), {
  $: (id) => nodes[id], document: doc, String,
  fetch: () => { loads++; return Promise.reject(new Error("no server")); },
});
const panel = nodes["composer-panel"], tune = nodes["composer-tune"];
// the listeners of the capture phase first; `between` stands for a listener placed before ours
const key = (k, prevented = false, between = () => {}, composing = false) => { const e = { key: k, defaultPrevented: prevented, isComposing: composing, target: doc.activeElement || doc.body }; for (const fn of doc.on["keydown!"] || []) fn(e); between(); for (const fn of doc.on.keydown || []) fn(e); };

// closed: Escape is not ours
key("Escape");
assert.strictEqual(panel.hidden, true);
assert.strictEqual(tune.focused, 0, "Escape with the panel closed does not move the focus");

// open, then Escape
tune.on.click();
assert.strictEqual(panel.hidden, false);
assert.strictEqual(tune.attrs["aria-expanded"], "true");
key("a");
assert.strictEqual(panel.hidden, false, "another key leaves the panel open");
doc.activeElement = at.panel;
key("Escape");
assert.strictEqual(panel.hidden, true, "Escape closes the panel");
assert.strictEqual(tune.attrs["aria-expanded"], "false");
assert.strictEqual(tune.classList.contains("on"), false);
assert.strictEqual(tune.focused, 1, "and the focus, which was inside, goes back to its button");

// Escape while typing the question: the panel closes, the focus stays in the question
tune.on.click();
doc.activeElement = at.input;
key("Escape");
assert.strictEqual(panel.hidden, true, "Escape in the question closes the panel");
assert.strictEqual(tune.focused, 1, "and the question keeps the focus: what is typed next goes on in it");

// nothing has the focus (a click on the page): it closes, and no focus is given
tune.on.click();
doc.activeElement = doc.body;
key("Escape");
assert.strictEqual(panel.hidden, true);
assert.strictEqual(tune.focused, 1);

// the focus is in the settings panel, which closes on its own Escape: one Escape closes one thing
tune.on.click();
doc.activeElement = at.settings;
// the settings close first and give the focus to their button: the key was still pressed in the settings
key("Escape", false, () => { doc.activeElement = at.elsewhere; });
assert.strictEqual(panel.hidden, false, "Escape in the settings closes the settings, not this panel too");
// the settings give the focus back to their button: the next Escape is for this panel
doc.activeElement = at.elsewhere;
key("Escape");
assert.strictEqual(panel.hidden, true, "with the settings closed, Escape closes the panel");
assert.strictEqual(tune.focused, 1);
tune.on.click();

// Escape that cancels a composition (IME) is not for the panel
doc.activeElement = at.input;
key("Escape", false, () => {}, true);
assert.strictEqual(panel.hidden, false, "Escape during a composition leaves the panel open");
key("Escape");
assert.strictEqual(panel.hidden, true);

// a list or a menu took the key for itself: the panel stays
tune.on.click();
key("Escape", true);
assert.strictEqual(panel.hidden, false, "Escape taken by something else leaves the panel open");

// a window is open above (modals.js closes it): one Escape closes one thing
windowOpen = true;
key("Escape");
assert.strictEqual(panel.hidden, false, "Escape closes the window above, not the panel under it");
// ... even when that window has closed itself by the time the key reaches the panel (the dictionary does)
key("Escape", false, () => { windowOpen = false; });
assert.strictEqual(panel.hidden, false, "a window that closes itself on Escape does not let the panel close too");
key("Escape");
assert.strictEqual(panel.hidden, true, "the next Escape closes the panel");
tune.on.click();

// a click elsewhere still closes it, without taking the focus
const focused = tune.focused;
for (const fn of doc.on.click) fn({ target: { closest: () => null } });
assert.strictEqual(panel.hidden, true);
assert.strictEqual(tune.focused, focused, "a click elsewhere leaves the focus where the click put it");
console.log("composer-panel: ok");
