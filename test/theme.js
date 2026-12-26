// Plain node check of public/theme.js (#776): the dark theme and any main colour stay readable. The colours come from
// style.css, as in the page. Run: node test/theme.js
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const pub = path.join(__dirname, "..", "public");
const css = fs.readFileSync(path.join(pub, "style.css"), "utf8").replace(/\/\*[\s\S]*?\*\//g, "");
const block = (start) => { const i = css.indexOf(start); assert.ok(i >= 0, start); return css.slice(i, css.indexOf("\n}", i)); };
const vars = (text) => Object.fromEntries([...text.matchAll(/(--[a-z0-9-]+):\s*([^;]+);/g)].map((m) => [m[1], m[2].trim()]));
const LIGHT = vars(block(":root {")), DARK = { ...LIGHT, ...vars(block(':root[data-theme="dark"] {')) };

// a page with only what theme.js touches: its storage, <html> and the colours in force
function page(storage, computerIsDark = false) {
  const own = {}, dataset = {}, events = {};
  const style = { setProperty: (k, v) => { own[k] = v; }, removeProperty: (k) => { delete own[k]; } };
  const value = (name) => { let v = own[name] || (dataset.theme === "dark" ? DARK : LIGHT)[name] || ""; for (let m; (m = v.match(/^var\((--[a-z0-9-]+)\)$/));) v = own[m[1]] || (dataset.theme === "dark" ? DARK : LIGHT)[m[1]] || ""; return v; };
  vm.runInNewContext(fs.readFileSync(path.join(pub, "theme.js"), "utf8"), {
    localStorage: { getItem: (k) => storage[k] || null },
    matchMedia: () => ({ matches: computerIsDark, addEventListener() {} }),
    getComputedStyle: () => ({ getPropertyValue: value }),
    document: { documentElement: { dataset, style }, readyState: "loading", querySelector: () => null, addEventListener() {} },
    addEventListener: (name, f) => { events[name] = f; },
  });
  return { value, dataset, own, events };
}
const rgb = (c) => (c[0] === "#" ? [1, 3, 5].map((i) => parseInt(c.slice(i, i + 2), 16)) : c.match(/[\d.]+/g).slice(0, 3).map(Number));
const light = (c) => rgb(c).map((v) => { v /= 255; return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; }).reduce((s, v, i) => s + v * [0.2126, 0.7152, 0.0722][i], 0);
const contrast = (a, b) => { const [x, y] = [light(a), light(b)].sort((m, n) => n - m); return (x + 0.05) / (y + 0.05); };

const PAIRS = [
  ["--texte-principal", "--fond-page"], ["--texte-principal", "--fond-surface"], ["--texte-principal", "--fond-surface-douce"],
  ["--texte-secondaire", "--fond-surface"], ["--texte-secondaire", "--fond-neutre"], ["--texte-accent", "--fond-surface"],
  ["--texte-accent-fort", "--fond-lavande"], ["--texte-accent-fort", "--fond-accent-doux"], ["--texte-bulle-utilisateur", "--fond-bulle-utilisateur"],
  ["--texte-sur-accent", "--action-principale"], ["--texte-sur-accent", "--action-principale-survol"],
  ["--etat-danger", "--etat-danger-fond"], ["--etat-succes", "--etat-succes-fond"], ["--etat-avertissement", "--etat-avertissement-fond"],
  ["--etat-erreur-texte", "--etat-erreur-fond"], ["--etat-info", "--etat-info-fond"],
];
// yellow and light colours are the hard ones: white text sits on the main colour
for (const theme of ["light", "dark"]) for (const accent of ["", "#ffee00", "#00ffcc", "#2563eb", "#1d8a5a", "#ff0000", "#ffffff", "#000000"]) {
  const p = page({ "nemos.theme": theme, "nemos.accent": accent });
  for (const [text, bg] of PAIRS) {
    const c = contrast(p.value(text), p.value(bg));
    assert.ok(c >= 4.5, `${theme} ${accent || "violet"}: ${text} on ${bg} = ${c.toFixed(2)}`);
  }
}
assert.strictEqual(page({}).dataset.theme, undefined, "light at first");
assert.deepStrictEqual(Object.keys(page({}).own), [], "the original colours are left alone");
assert.strictEqual(page({ "nemos.theme": "auto" }, true).dataset.theme, "dark", "follows the computer");
assert.strictEqual(page({ "nemos.theme": "auto" }).dataset.theme, undefined);
assert.deepStrictEqual(Object.keys(page({ "nemos.accent": "red;}" }).own), [], "only a real colour");
const printed = page({ "nemos.theme": "dark" });
printed.events.beforeprint();
assert.strictEqual(printed.dataset.theme, undefined, "printed in light");
console.log("theme: ok");
