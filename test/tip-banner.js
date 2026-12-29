// Plain node check of #811, run on the real code of public/tips.js with a fake page: in the Dialogue the
// "Le saviez-vous ?" banner sits on its own line above the text bar, elsewhere it goes back to where it was in the page.
// It used to float over the left panel, and over the microphone in a small window.
// Run: node test/tip-banner.js
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const pub = path.join(__dirname, "..", "public");
const tips = fs.readFileSync(path.join(pub, "tips.js"), "utf8");
const css = fs.readFileSync(path.join(pub, "style.css"), "utf8");

// a tiny page: parents with ordered children
const node = (name) => ({ name, children: [], parentNode: null, dataset: {}, on: {}, hidden: false, textContent: "",
  classList: { add() {}, remove() {}, contains: () => false }, setAttribute() {}, addEventListener(k, fn) { this.on[k] = fn; },
  get nextElementSibling() { const c = this.parentNode.children; return c[c.indexOf(this) + 1] || null; },
  insertBefore(n, ref) { if (n.parentNode) n.parentNode.children.splice(n.parentNode.children.indexOf(n), 1); n.parentNode = this; this.children.splice(ref ? this.children.indexOf(ref) : this.children.length, 0, n); },
  prepend(n) { this.insertBefore(n, this.children[0] || null); }, append(n) { this.insertBefore(n, null); } });

function page(view) {
  const body = node("body"), wrap = node("composer-wrap"), box = node("tip-banner"), root = node("html"), nodes = { "tip-banner": box };
  body.append(wrap); body.append(box); body.append(node("update-card")); wrap.append(node("text-form"));
  box.hidden = true; root.dataset.view = view;
  let changed = () => {};
  const document = { documentElement: root, title: "Nemos", hidden: false, addEventListener() {},
    getElementById: (id) => nodes[id] || (nodes[id] = node(id)), querySelector: (q) => (q === ".composer-wrap" ? wrap : null) };
  const window = { addEventListener() {} };
  vm.runInNewContext(tips, { document, window, $: document.getElementById, localStorage: { getItem: () => null, setItem() {}, removeItem() {} },
    fetch: () => Promise.reject(new Error("no server")), setTimeout() {}, setInterval() {}, console, Date, Math, JSON, Number, String,
    MutationObserver: class { constructor(fn) { this.fn = fn; } observe(el, o) { if (el === root && (o.attributeFilter || []).includes("data-view")) changed = this.fn; } } });
  return { body, wrap, box, go(v) { root.dataset.view = v; changed(); }, order: (n) => n.children.map((c) => c.name).join(" ") };
}

const p = page("dialog");
assert.strictEqual(p.order(p.wrap), "tip-banner text-form", "in the Dialogue the banner is above the text bar");
p.go("notes");
assert.strictEqual(p.order(p.wrap), "text-form", "it leaves the Dialogue with the view");
assert.strictEqual(p.order(p.body), "composer-wrap tip-banner update-card", "and goes back to its own place in the page");
p.go("code");
assert.strictEqual(p.order(p.body), "composer-wrap tip-banner update-card");
p.go("dialog");
assert.strictEqual(p.order(p.wrap), "tip-banner text-form", "and comes back above the text bar");
assert.strictEqual(page("notes").order(page("notes").wrap), "text-form", "opened on another view, it floats");

// on its own line it takes part in the layout: a fixed banner would still cover what is under it
assert.ok(/\.composer-wrap > \.tip-banner \{[^}]*position: static/.test(css), "above the text bar it is not a floating box");
// the page has no spare height: the sphere gives way first, then the text of the banner, never the text bar (a fixed
// reserve forgot the information bars and a long question)
const shown = "\\.stage:has\\(> \\.composer-wrap > \\.tip-banner:not\\(\\[hidden\\]\\)\\) ";
assert.ok(new RegExp(shown + "> \\.orb-wrap \\{[^}]*flex: 0 1000 auto").test(css), "the sphere makes room for the banner");
assert.ok(new RegExp(shown + "\\.composer-wrap > :not\\(\\.tip-banner\\) \\{[^}]*flex: none").test(css), "the text bar never shrinks");
assert.ok(/\.composer-wrap > \.tip-banner \{[^}]*min-height: 0; overflow-y: auto/.test(css), "a squeezed banner scrolls");
// each of these was needed to keep the text bar and the buttons in reach at some size, measured in a real page
const from = css.indexOf("@media (min-height: 701px) {\n  :where(html:not(.welcoming, .tutoring))"), roomy = css.slice(from, css.indexOf("\n}\n", from));
assert.ok(from > 0, "the layout changes only in a window tall enough, and not under the welcome guide or a tutorial");
for (const l of roomy.split("\n").slice(1)) if (l.includes("{")) assert.ok(l.startsWith("  :where(html:not(.welcoming, .tutoring)) "), l);
const rule = (end, body) => assert.ok(roomy.split("\n").some((l) => l.includes(end + " {") && l.includes(body)), end + " { " + body);
rule(":not([hidden])) .composer-wrap", "flex: 0 1 auto; min-height: 0; display: flex");
rule(":not([hidden])) > .log", "flex: 1 1 0");
rule(".stage.has-conv:has(> .composer-wrap > .tip-banner:not([hidden])) > .log", "min-height: 72px");
// two columns: the second row holds the agent picker when a bar takes the first one, so it is never 0
rule(".stage.has-conv:has(> .composer-wrap > .tip-banner:not([hidden]))", "grid-template-rows: auto auto minmax(80px, 4fr) auto auto minmax(0, 1fr) minmax(0, auto)");
rule(".stage.has-conv:has(> .composer-wrap > .tip-banner:not([hidden])) > .composer-wrap", "align-self: stretch");
rule(".stage.has-conv:has(> .composer-wrap > .tip-banner:not([hidden])) > .orb-wrap", "height: 100%");
assert.ok(css.includes("@media (max-height: 700.98px) { .composer-wrap > .tip-banner { display: none; } }"), "a low window: it waits");
assert.ok(css.includes("@media (max-width: 1000px), (max-height: 700.98px) { body > .tip-banner { display: none; } }"), "a small window has no free corner");
// a banner that waits for a taller window is not on screen: it must not hold back the donation bar
assert.ok(/tip\.offsetHeight/.test(fs.readFileSync(path.join(pub, "donate.js"), "utf8")), "donate.js looks at what is on screen");
console.log("tip-banner: ok");
