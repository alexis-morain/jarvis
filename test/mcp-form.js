// Plain node check of the form of an MCP server (Settings > Services, mcp-ui.js): « Ajouter et tester » sends the
// server and hands it to the page, and what the engine refuses is said in the form. The helper that writes this
// message was once removed while the form still called it: the click did nothing at all.
// Run: node test/mcp-form.js
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

// just enough of a page: elements that keep their children, their listeners and what is set on them
class El {
  constructor(tag) { this.tagName = tag; this.children = []; this.listeners = {}; this.attrs = {}; this.dataset = {}; this.className = ""; this.textContent = ""; this.value = ""; }
  append(...kids) { for (const k of kids) if (k instanceof El) { k.parent = this; this.children.push(k); } }
  remove() { if (this.parent) this.parent.children = this.parent.children.filter((k) => k !== this); }
  setAttribute(k, v) { this.attrs[k] = v; }
  addEventListener(type, fn) { (this.listeners[type] = this.listeners[type] || []).push(fn); }
  all() { return this.children.flatMap((k) => [k, ...k.all()]); }
  querySelectorAll(sel) { return this.all().filter((k) => sel.startsWith(".") ? k.className.split(" ").includes(sel.slice(1)) : k.tagName === sel); }
  querySelector(sel) { return this.querySelectorAll(sel)[0] || null; }
  click() { return Promise.all((this.listeners.click || []).map((fn) => fn({ target: this }))); }
}
const body = new El("body");
const calls = [];
let answer = {};
const ctx = {
  window: {},
  document: {
    head: new El("head"), body,
    createElement: (tag) => new El(tag),
    createTextNode: () => new El("#text"),
    getElementById: (id) => body.all().find((k) => k.id === id) || null,
  },
  Option: function (text, value) { const o = new El("option"); o.textContent = text; o.value = value; return o; },
  fetch: async (url, init) => { calls.push([init.method, url, init.body ? JSON.parse(init.body) : null]); return { json: async () => answer }; },
};
vm.runInNewContext(fs.readFileSync(path.join(__dirname, "..", "public", "mcp-ui.js"), "utf8"), ctx);
const ui = ctx.window.McpUi;
assert.ok(ui && ui.form, "mcp-ui.js sets window.McpUi");

const button = (box, label) => box.all().find((k) => k.tagName === "button" && k.textContent === label);
const fill = (box, values) => box.all().filter((k) => k.tagName === "input" && k.type === "text").forEach((k, i) => { if (values[i] !== undefined) k.value = values[i]; });

(async () => {
  // a new server: sent, then handed to the page
  let saved = null;
  let box = new El("div"); body.append(box);
  ui.form(box, null, (s) => { saved = s; });
  fill(box, ["Fichiers", "npx", "-y serveur"]);
  box.querySelector("select").value = "stdio";
  answer = { server: { id: "m1", name: "Fichiers" } };
  const add = button(box, "Ajouter et tester");
  assert.ok(add, "the form has its « Ajouter et tester » button");
  await add.click();
  assert.deepStrictEqual(calls.map((c) => c.slice(0, 2)), [["POST", "/api/mcp"]], "the server is sent to the engine");
  assert.strictEqual(calls[0][2].name, "Fichiers");
  assert.strictEqual(calls[0][2].command, "npx");
  assert.deepStrictEqual(saved, { id: "m1", name: "Fichiers" }, "the page receives the server that was added");
  assert.strictEqual(add.disabled, false, "the button can be used again");
  box.remove();

  // what the engine refuses is said in the form, and nothing is handed to the page
  saved = null; calls.length = 0;
  box = new El("div"); body.append(box);
  ui.form(box, null, (s) => { saved = s; });
  answer = { error: "Donne un nom à ce serveur." };
  await button(box, "Ajouter et tester").click();
  const said = ctx.document.getElementById("mcp-form-msg");
  assert.strictEqual(said.textContent, "Donne un nom à ce serveur.");
  assert.strictEqual(said.className, "warn");
  assert.strictEqual(saved, null);
  box.remove();

  // a server that exists: saved by its own address
  calls.length = 0;
  box = new El("div"); body.append(box);
  ui.form(box, { id: "m1", name: "Fichiers", transport: "http", command: "", args: [], url: "https://exemple.com/mcp", env: [], headers: [] }, (s) => { saved = s; });
  answer = { server: { id: "m1", name: "Fichiers" } };
  await button(box, "Enregistrer").click();
  assert.deepStrictEqual(calls.map((c) => c.slice(0, 2)), [["PUT", "/api/mcp/m1"]]);
  assert.deepStrictEqual(saved, { id: "m1", name: "Fichiers" });
  box.remove();

  // bringing servers in from another app: nothing ticked is said, not thrown
  calls.length = 0;
  const slot = new El("div"); body.append(slot);
  answer = { sources: [{ id: "claude-desktop", label: "Claude Desktop", files: ["a.json"], servers: [{ key: "k1", name: "Fichiers", transport: "stdio", command: "npx", args: [], env: [], headers: [] }] }] };
  await ui.showImport(slot, () => {});
  const go = button(slot, "Importer la sélection");
  assert.ok(go, "the import has its button");
  await go.click();
  assert.strictEqual(ctx.document.getElementById("mcp-import-msg").textContent, "Coche au moins un serveur.");
  assert.deepStrictEqual(calls.map((c) => c.slice(0, 2)), [["GET", "/api/mcp/import"]], "nothing is imported");

  console.log("mcp-form: ok");
})().catch((e) => { console.error(e); process.exit(1); });
