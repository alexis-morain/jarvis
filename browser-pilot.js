// Piloted browser (#162, step 8): a Chrome with its own empty profile, separate from Jarvis's window and from the user's
// Chrome (no saved sessions, passwords or cards), driven through the DevTools protocol on 127.0.0.1 with Node's own WebSocket.
// Chrome picks a free port (--remote-debugging-port=0) and only listens on loopback; we never pass --remote-allow-origins,
// so no web page can open the debugging socket. Never touches password or payment fields.
const fs = require("fs");
const path = require("path");
const os = require("os");
const { spawn } = require("child_process");

let DIR = "", checkUrl = () => ({ error: "?" }), allowedHost = () => true;
let proc = null, ws = null, seq = 0;
const calls = new Map();

function init(o) {
  DIR = path.join(o.dataDir, "navigateur-pilote");
  checkUrl = o.checkUrl;
  allowedHost = o.allowedHost;
}

function findChrome() {
  const env = process.env;
  const list = process.platform === "win32"
    ? [env.PROGRAMFILES, env["PROGRAMFILES(X86)"], env.LOCALAPPDATA].filter(Boolean).flatMap((b) => [path.join(b, "Google", "Chrome", "Application", "chrome.exe"), path.join(b, "Microsoft", "Edge", "Application", "msedge.exe")])
    : process.platform === "darwin"
      ? ["/Applications/Google Chrome.app/Contents/MacOS/Google Chrome", "/Applications/Chromium.app/Contents/MacOS/Chromium", "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge"]
      : String(env.PATH || "").split(":").flatMap((d) => ["google-chrome", "google-chrome-stable", "chromium", "chromium-browser"].map((n) => path.join(d, n)));
  return list.find((f) => { try { return fs.statSync(f).isFile(); } catch (_) { return false; } }) || null;
}

const isOpen = () => !!(proc && ws && ws.readyState === 1);

// ---- the user's turn (#508): a sign-in or a captcha is theirs ----
// While they act, every order to the page is refused here, at the only way out: nothing is read, nothing is kept.
let paused = false, pauseTimer = null;
async function pause(ms) {
  if (!isOpen()) return;
  try { await send("Page.bringToFront"); await send("Page.disable"); } catch (_) {}
  paused = true;
  clearTimeout(pauseTimer);
  pauseTimer = setTimeout(resume, ms);
  pauseTimer.unref();
}
function resume() {
  clearTimeout(pauseTimer);
  if (!paused) return;
  paused = false;
  if (isOpen()) send("Page.enable").catch(() => {});
}
const isPaused = () => paused;
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));

function send(method, params = {}, timeout = 15000) {
  return new Promise((resolve, reject) => {
    if (!isOpen()) return reject(new Error("closed"));
    if (paused) return reject(new Error("paused"));
    const id = ++seq;
    const t = setTimeout(() => { calls.delete(id); reject(new Error("timeout")); }, timeout);
    calls.set(id, (m) => { clearTimeout(t); m.error ? reject(new Error(m.error.message || "cdp")) : resolve(m.result || {}); });
    ws.send(JSON.stringify({ id, method, params }));
  });
}
const loadWaiters = new Set();
function waitLoad(ms = 15000) { return new Promise((ok) => { const t = setTimeout(() => { loadWaiters.delete(done); ok(); }, ms); const done = () => { clearTimeout(t); loadWaiters.delete(done); ok(); }; loadWaiters.add(done); }); }

async function start() {
  if (isOpen()) return {};
  if (typeof WebSocket !== "function") return { error: "Le navigateur piloté a besoin d'une version plus récente de Node.js (22 ou plus)." };
  const chrome = findChrome();
  if (!chrome) return { error: "Je ne trouve pas Google Chrome (ou Edge) pour le navigateur piloté." };
  fs.mkdirSync(DIR, { recursive: true });
  const portFile = path.join(DIR, "DevToolsActivePort");
  fs.rmSync(portFile, { force: true });
  proc = spawn(chrome, ["--user-data-dir=" + DIR, "--remote-debugging-port=0", "--no-first-run", "--no-default-browser-check", "--disable-extensions", "--disable-sync",
    "--password-store=basic", "--disable-features=AutofillServerCommunication", "--new-window", ...(process.env.JARVIS_PILOT_HEADLESS ? ["--headless=new"] : []), "about:blank"], { stdio: "ignore", windowsHide: false }); // JARVIS_PILOT_HEADLESS: tests only
  proc.on("exit", () => { proc = null; try { if (ws) ws.close(); } catch (_) {} ws = null; });
  proc.on("error", () => { proc = null; });
  let port = 0;
  for (let i = 0; i < 60 && !port; i++) {
    await sleep(250);
    try { port = parseInt(fs.readFileSync(portFile, "utf8").split("\n")[0], 10) || 0; } catch (_) {}
  }
  if (!port) { close(); return { error: "Le navigateur piloté n'a pas démarré." }; }
  let list;
  try { list = await (await fetch(`http://127.0.0.1:${port}/json/list`, { signal: AbortSignal.timeout(5000) })).json(); } catch (_) { close(); return { error: "Je n'arrive pas à piloter le navigateur." }; }
  const page = (list || []).find((t) => t.type === "page" && /^ws:\/\/127\.0\.0\.1:/.test(t.webSocketDebuggerUrl || ""));
  if (!page) { close(); return { error: "Je n'arrive pas à piloter le navigateur." }; }
  ws = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((ok, ko) => { const t = setTimeout(() => ko(new Error("ws")), 5000); ws.onopen = () => { clearTimeout(t); ok(); }; ws.onerror = () => { clearTimeout(t); ko(new Error("ws")); }; }).catch(() => {});
  if (!isOpen()) { close(); return { error: "Je n'arrive pas à piloter le navigateur." }; }
  ws.onmessage = (e) => {
    let m; try { m = JSON.parse(e.data); } catch (_) { return; }
    if (m.id && calls.has(m.id)) { const c = calls.get(m.id); calls.delete(m.id); c(m); }
    else if (m.method === "Page.loadEventFired") for (const w of [...loadWaiters]) w();
  };
  ws.onclose = () => { ws = null; };
  await send("Page.enable");
  return {};
}

// Runs a small script in the page; values go in through JSON, never pasted into code.
async function evaluate(fn, ...args) {
  const r = await send("Runtime.evaluate", { expression: `(${fn})(...${JSON.stringify(args)})`, returnByValue: true, awaitPromise: true });
  if (r.exceptionDetails) throw new Error("page");
  return r.result ? r.result.value : undefined;
}
async function currentHostOk() {
  const href = await evaluate(() => location.href);
  if (!/^https?:/.test(href || "")) return { error: "Aucune page web ouverte dans le navigateur piloté." };
  const c = checkUrl(href);
  if (c.error) return c;
  if (!allowedHost(c.host)) return { error: "Le site " + c.host + " n'est pas dans les domaines autorisés du navigateur piloté." };
  return {};
}
const wrap = (f) => async (...a) => { try { return await f(...a); } catch (e) { return { error: e && e.message === "paused" ? "C'est à toi de jouer dans le navigateur piloté : clique d'abord sur « C'est fait, continue »." : e && e.message === "timeout" ? "Le navigateur piloté ne répond pas." : "L'action dans le navigateur piloté a échoué." }; } };

const open = wrap(async (url) => {
  const s = await start();
  if (s.error) return s;
  const load = waitLoad();
  await send("Page.navigate", { url });
  await load;
  const ok = await currentHostOk();
  if (ok.error) { await send("Page.navigate", { url: "about:blank" }); return ok; }
  const title = await evaluate(() => document.title);
  return { ok: true, message: "Page ouverte dans le navigateur piloté : " + (title || url) + "." };
});

// Page text plus the visible fields and buttons, for the model (untrusted content).
const read = wrap(async () => {
  if (!isOpen()) return { error: "Le navigateur piloté n'est pas ouvert : demande d'abord d'ouvrir une page." };
  const ok = await currentHostOk();
  if (ok.error) return ok;
  const v = await evaluate(() => {
    const vis = (e) => { const r = e.getBoundingClientRect(); return r.width > 0 && r.height > 0 && getComputedStyle(e).visibility !== "hidden"; };
    const label = (e) => (e.labels && e.labels[0] && e.labels[0].innerText) || e.getAttribute("aria-label") || e.placeholder || e.name || "";
    const fields = [...document.querySelectorAll("input,textarea,select")].filter((e) => vis(e) && !/^(password|hidden|file)$/i.test(e.type || ""))
      .slice(0, 40).map((e) => ({ label: label(e).trim().slice(0, 80), name: (e.name || "").slice(0, 60), type: e.type || e.tagName.toLowerCase() }));
    const buttons = [...document.querySelectorAll("button,a,[role=button],input[type=submit],input[type=button]")].filter(vis)
      .map((e) => (e.innerText || e.value || e.getAttribute("aria-label") || "").trim().replace(/\s+/g, " ").slice(0, 60)).filter(Boolean);
    // what only the user can do: a sign-in, or a captcha big enough to be one to solve (not the invisible badge)
    const captcha = [...document.querySelectorAll("iframe")].some((e) => { const r = e.getBoundingClientRect(); return r.width > 200 && r.height > 60 && /recaptcha|hcaptcha|turnstile|challenges\.cloudflare|captcha/i.test(e.src || ""); });
    const blocked = captcha ? "captcha" : [...document.querySelectorAll("input[type=password]")].some(vis) ? "connexion" : "";
    return { blocked, title: document.title, url: location.href, text: (document.body ? document.body.innerText : "").slice(0, 7000), fields, buttons: [...new Set(buttons)].slice(0, 60) };
  });
  return { ok: true, ...v };
});

const click = wrap(async (text) => {
  if (!isOpen()) return { error: "Le navigateur piloté n'est pas ouvert." };
  const ok = await currentHostOk();
  if (ok.error) return ok;
  const load = waitLoad(4000);
  const r = await evaluate((want) => {
    const n = (t) => String(t || "").toLowerCase().normalize("NFD").replace(/[̀-ͯ]/g, "").replace(/\s+/g, " ").trim();
    const w = n(want);
    const els = [...document.querySelectorAll("button,a,[role=button],input[type=submit],input[type=button],label,summary")];
    const txt = (e) => n(e.innerText || e.value || e.getAttribute("aria-label"));
    const el = els.find((e) => txt(e) === w) || els.find((e) => txt(e).includes(w));
    if (!el) return { error: "notfound" };
    const form = el.closest("form");
    if (form && form.querySelector("input[type=password],[autocomplete^=cc-]") && (el.type === "submit" || el.tagName === "BUTTON")) return { error: "sensitive" };
    el.scrollIntoView({ block: "center" });
    el.click();
    return { ok: true, label: (el.innerText || el.value || "").trim().slice(0, 60) };
  }, text);
  if (r && r.error === "notfound") return { error: "Je ne trouve pas « " + text + " » sur la page." };
  if (r && r.error === "sensitive") return { error: "Refusé : ce formulaire contient un mot de passe ou une carte bancaire." };
  await load;
  const after = await currentHostOk();
  if (after.error) { await send("Page.navigate", { url: "about:blank" }); return after; }
  return { ok: true, message: "Clic sur « " + ((r && r.label) || text) + " »." };
});

const fill = wrap(async (field, value) => {
  if (!isOpen()) return { error: "Le navigateur piloté n'est pas ouvert." };
  const ok = await currentHostOk();
  if (ok.error) return ok;
  const r = await evaluate((want, val) => {
    const n = (t) => String(t || "").toLowerCase().normalize("NFD").replace(/[̀-ͯ]/g, "").replace(/\s+/g, " ").trim();
    const w = n(want);
    const label = (e) => n((e.labels && e.labels[0] && e.labels[0].innerText) || e.getAttribute("aria-label") || e.placeholder || e.name || e.id);
    const els = [...document.querySelectorAll("input,textarea,select")].filter((e) => !/^(hidden|file|submit|button|image)$/i.test(e.type || ""));
    const el = els.find((e) => label(e) === w) || els.find((e) => label(e).includes(w));
    if (!el) return { error: "notfound" };
    const sens = /password|passwd|mot.?de.?passe|card|carte|cvc|cvv|iban|bic|cc-|secu|ssn/i;
    if (el.type === "password" || /^cc-/.test(el.autocomplete || "") || sens.test((el.name || "") + " " + (el.id || "") + " " + (el.autocomplete || "") + " " + label(el))) return { error: "sensitive" };
    el.focus();
    const proto = el.tagName === "TEXTAREA" ? HTMLTextAreaElement.prototype : el.tagName === "SELECT" ? HTMLSelectElement.prototype : HTMLInputElement.prototype;
    Object.getOwnPropertyDescriptor(proto, "value").set.call(el, val);
    el.dispatchEvent(new Event("input", { bubbles: true }));
    el.dispatchEvent(new Event("change", { bubbles: true }));
    window.__jarvisLastField = el;
    return { ok: true };
  }, field, value);
  if (r && r.error === "notfound") return { error: "Je ne trouve pas le champ « " + field + " »." };
  if (r && r.error === "sensitive") return { error: "Refusé : Jarvis ne remplit jamais de mot de passe ni de données bancaires." };
  return { ok: true, message: "Champ « " + field + " » rempli." };
});

const submit = wrap(async () => {
  if (!isOpen()) return { error: "Le navigateur piloté n'est pas ouvert." };
  const ok = await currentHostOk();
  if (ok.error) return ok;
  const load = waitLoad(8000);
  const r = await evaluate(() => {
    const last = window.__jarvisLastField;
    const form = (last && last.form) || (document.forms.length === 1 ? document.forms[0] : null);
    if (!form) return { error: "noform" };
    if (form.querySelector("input[type=password],[autocomplete^=cc-]")) return { error: "sensitive" };
    if (form.requestSubmit) form.requestSubmit(); else form.submit();
    return { ok: true };
  });
  if (r && r.error === "noform") return { error: "Je ne sais pas quel formulaire envoyer : remplis d'abord un champ." };
  if (r && r.error === "sensitive") return { error: "Refusé : ce formulaire contient un mot de passe ou une carte bancaire." };
  await load;
  return { ok: true, message: "Formulaire envoyé." };
});

function close() {
  paused = false;
  clearTimeout(pauseTimer);
  try { if (ws) ws.close(); } catch (_) {}
  ws = null;
  for (const [, c] of calls) c({ error: { message: "closed" } });
  calls.clear();
  if (proc) { try { proc.kill(); } catch (_) {} proc = null; }
  return Promise.resolve({ ok: true, message: "Navigateur piloté fermé." });
}

module.exports = { init, open, read, click, fill, submit, close, pause, resume, isPaused, isOpen, findChrome };
