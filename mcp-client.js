// Minimal MCP client (Model Context Protocol), Node only: stdio (a spawned command, one JSON-RPC message per line)
// and streamable HTTP (JSON-RPC POSTs, answered in JSON or as a short event stream). Only what Jarvis needs:
// initialize, tools/list, tools/call. The server's own requests (sampling, roots…) are refused, except ping.
const { spawn, execFileSync } = require("child_process");

const PROTOCOL = "2025-06-18";
const IS_WIN = process.platform === "win32";
const CLIENT = { name: "jarvis", version: "1" };

class McpError extends Error {
  constructor(message, code) { super(message); this.code = code; }
}

// Windows: npx, uvx… are .cmd scripts that only start through the shell, so every argument is quoted for cmd.exe.
const winQuote = (a) => (/^[A-Za-z0-9_\-.:\\/=@+,]+$/.test(a) ? a : '"' + String(a).replace(/"/g, '""') + '"');

class StdioClient {
  constructor({ command, args = [], env = {}, cwd, timeout = 30000 }) {
    this.command = command; this.args = args; this.env = env; this.cwd = cwd; this.timeout = timeout;
    this.seq = 0; this.waits = new Map(); this.buf = ""; this.stderr = ""; this.proc = null; this.closed = false;
  }
  start() {
    const opts = { env: { ...process.env, ...this.env }, cwd: this.cwd || undefined, windowsHide: true, stdio: ["pipe", "pipe", "pipe"] };
    try {
      this.proc = IS_WIN ? spawn([this.command, ...this.args].map(winQuote).join(" "), { ...opts, shell: true }) : spawn(this.command, this.args, opts);
    } catch (e) { throw new McpError("Impossible de lancer la commande « " + this.command + " ».", "spawn"); }
    this.proc.stdout.setEncoding("utf8");
    this.proc.stdout.on("data", (d) => this.onData(d));
    this.proc.stderr.setEncoding("utf8");
    // kept short, for the error message only (it may contain secrets: never logged)
    this.proc.stderr.on("data", (d) => { this.stderr = (this.stderr + d).slice(-2000); });
    this.proc.on("error", (e) => this.fail(e.code === "ENOENT" ? "Commande introuvable : « " + this.command + " ». Vérifie qu'elle est installée." : "Impossible de lancer la commande « " + this.command + " »."));
    this.proc.on("exit", (code) => this.fail("Le serveur MCP s'est arrêté" + (code != null ? " (code " + code + ")" : "") + "."));
    this.proc.stdin.on("error", () => {});
  }
  onData(d) {
    this.buf += d;
    if (this.buf.length > 20e6) { this.buf = ""; return this.fail("Réponse trop longue du serveur MCP."); }
    let i;
    while ((i = this.buf.indexOf("\n")) >= 0) {
      const line = this.buf.slice(0, i).trim();
      this.buf = this.buf.slice(i + 1);
      if (!line) continue;
      let msg;
      try { msg = JSON.parse(line); } catch (_) { continue; } // servers sometimes print logs on stdout
      this.onMessage(msg);
    }
  }
  onMessage(msg) {
    if (msg && msg.method && msg.id !== undefined) { // a request from the server
      const reply = msg.method === "ping" ? { jsonrpc: "2.0", id: msg.id, result: {} } : { jsonrpc: "2.0", id: msg.id, error: { code: -32601, message: "Method not supported" } };
      return this.write(reply);
    }
    if (!msg || msg.id === undefined) return; // notification
    const w = this.waits.get(msg.id);
    if (!w) return;
    this.waits.delete(msg.id);
    clearTimeout(w.timer);
    if (msg.error) w.reject(new McpError("Le serveur MCP a répondu une erreur : " + String(msg.error.message || msg.error.code).slice(0, 300), "rpc"));
    else w.resolve(msg.result || {});
  }
  write(obj) { if (this.proc && this.proc.stdin.writable) this.proc.stdin.write(JSON.stringify(obj) + "\n"); }
  fail(message) {
    const tail = this.stderr.trim().split(/\r?\n/).slice(-1)[0] || "";
    for (const [, w] of this.waits) { clearTimeout(w.timer); w.reject(new McpError(message + (tail ? " " + tail.slice(0, 200) : ""), "closed")); }
    this.waits.clear();
    this.closed = true;
  }
  request(method, params, timeout = this.timeout) {
    if (this.closed) return Promise.reject(new McpError("Le serveur MCP est arrêté.", "closed"));
    const id = ++this.seq;
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => { this.waits.delete(id); reject(new McpError("Le serveur MCP met trop de temps à répondre.", "timeout")); }, timeout);
      this.waits.set(id, { resolve, reject, timer });
      this.write({ jsonrpc: "2.0", id, method, params });
    });
  }
  notify(method, params) { this.write({ jsonrpc: "2.0", method, ...(params ? { params } : {}) }); }
  async connect() {
    this.start();
    const r = await this.request("initialize", { protocolVersion: PROTOCOL, capabilities: {}, clientInfo: CLIENT });
    this.info = r.serverInfo || {};
    this.notify("notifications/initialized");
    return r;
  }
  close() {
    this.fail("Le serveur MCP est arrêté.");
    const p = this.proc;
    this.proc = null;
    if (!p || p.exitCode !== null) return;
    try { p.stdin.end(); } catch (_) {}
    // Windows: the shell started the real server as a child, so the whole tree goes
    if (IS_WIN && p.pid) { try { execFileSync("taskkill", ["/pid", String(p.pid), "/T", "/F"], { windowsHide: true, stdio: "ignore" }); } catch (_) {} }
    else try { p.kill(); } catch (_) {}
  }
}

class HttpClient {
  // auth(renew): the current access token of a service connected in one click (mcp.js); renew = the last one was refused
  constructor({ url, headers = {}, timeout = 30000, auth = null }) {
    this.auth = auth; this.url = url; this.headers = headers; this.timeout = timeout; this.seq = 0; this.session = ""; this.version = "";
  }
  async post(body, timeout) {
    const h = { "Content-Type": "application/json", Accept: "application/json, text/event-stream", ...this.headers };
    if (this.auth) h.Authorization = "Bearer " + (await this.auth(false));
    if (this.session) h["Mcp-Session-Id"] = this.session;
    if (this.version) h["MCP-Protocol-Version"] = this.version;
    let res;
    try {
      res = await fetch(this.url, { method: "POST", headers: h, body: JSON.stringify(body), signal: AbortSignal.timeout(timeout || this.timeout) });
    } catch (e) {
      throw new McpError(e.name === "TimeoutError" ? "Le serveur MCP met trop de temps à répondre." : "Impossible de joindre le serveur MCP (vérifie l'adresse et ta connexion).", e.name === "TimeoutError" ? "timeout" : "network");
    }
    return res;
  }
  async request(method, params, timeout) {
    const id = ++this.seq;
    let res = await this.post({ jsonrpc: "2.0", id, method, params }, timeout);
    if (res.status === 401 && this.auth) { await this.auth(true); res = await this.post({ jsonrpc: "2.0", id, method, params }, timeout); }
    const sid = res.headers.get("mcp-session-id");
    if (sid) this.session = sid;
    if (res.status === 401 || res.status === 403) throw new McpError("Le serveur MCP refuse l'accès (" + res.status + ") : vérifie l'en-tête d'authentification.", "auth");
    if (!res.ok) throw new McpError("Le serveur MCP répond une erreur " + res.status + ".", "http");
    const type = res.headers.get("content-type") || "";
    const text = await res.text().catch(() => "");
    let msg = null;
    if (type.includes("text/event-stream")) {
      // one or more events; the answer is the message carrying our id
      for (const block of text.split(/\r?\n\r?\n/)) {
        const data = block.split(/\r?\n/).filter((l) => l.startsWith("data:")).map((l) => l.slice(5).replace(/^ /, "")).join("\n");
        if (!data) continue;
        try { const m = JSON.parse(data); if (m && m.id === id) { msg = m; break; } } catch (_) {}
      }
    } else {
      try { msg = JSON.parse(text); } catch (_) {}
      if (Array.isArray(msg)) msg = msg.find((m) => m && m.id === id) || null;
    }
    if (!msg) throw new McpError("Réponse illisible du serveur MCP.", "parse");
    if (msg.error) throw new McpError("Le serveur MCP a répondu une erreur : " + String(msg.error.message || msg.error.code).slice(0, 300), "rpc");
    return msg.result || {};
  }
  async notify(method) { try { await this.post({ jsonrpc: "2.0", method }, 10000); } catch (_) {} }
  async connect() {
    const r = await this.request("initialize", { protocolVersion: PROTOCOL, capabilities: {}, clientInfo: CLIENT });
    this.version = r.protocolVersion || PROTOCOL;
    this.info = r.serverInfo || {};
    await this.notify("notifications/initialized");
    return r;
  }
  close() {
    // ends the session on the server side when it keeps one (best effort, not awaited)
    if (!this.session) return;
    const h = { ...this.headers, "Mcp-Session-Id": this.session };
    this.session = "";
    fetch(this.url, { method: "DELETE", headers: h, signal: AbortSignal.timeout(3000) }).catch(() => {});
  }
}

// every page of tools/list
async function listTools(client) {
  const out = [];
  let cursor;
  for (let page = 0; page < 20; page++) {
    const r = await client.request("tools/list", cursor ? { cursor } : {});
    for (const t of r.tools || []) if (t && typeof t.name === "string") out.push(t);
    if (!r.nextCursor) break;
    cursor = r.nextCursor;
  }
  return out;
}

// The text of a tools/call result: text parts, the text of embedded resources, a mark for the rest.
function resultText(r) {
  const parts = [];
  for (const c of (r && r.content) || []) {
    if (!c) continue;
    if (c.type === "text") parts.push(String(c.text || ""));
    else if (c.type === "resource" && c.resource) parts.push(c.resource.text ? String(c.resource.text) : "[ressource " + (c.resource.uri || "") + "]");
    else if (c.type === "resource_link") parts.push("[lien " + (c.uri || c.name || "") + "]");
    else if (c.type === "image") parts.push("[image]");
    else if (c.type === "audio") parts.push("[audio]");
  }
  if (!parts.length && r && r.structuredContent) parts.push(JSON.stringify(r.structuredContent));
  return parts.join("\n").trim();
}

function create(cfg) {
  return cfg.transport === "http" ? new HttpClient(cfg) : new StdioClient(cfg);
}

module.exports = { create, listTools, resultText, StdioClient, HttpClient, McpError, PROTOCOL };
