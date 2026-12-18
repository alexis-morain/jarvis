// Native speech engines used by live dictation, Dialogue and the Assistant.
const crypto = require("crypto");
const fs = require("fs");
const path = require("path");
const { spawn } = require("child_process");

let meetings = null;
let helper = "";
let active = null;
let windowsReady = false;
const clients = new Set();

function configure(opts = {}) {
  meetings = opts.meetings || meetings;
  helper = opts.helper || helper;
}

function publish(data) {
  const line = `data: ${JSON.stringify({ action: "speech", ...data })}\n\n`;
  for (const res of clients) { try { res.write(line); } catch (_) { clients.delete(res); } }
}

function addClient(res) {
  clients.add(res);
  if (active) res.write(`data: ${JSON.stringify({ action: "speech", type: "started", id: active.id, mode: active.mode })}\n\n`);
}

function removeClient(res) {
  clients.delete(res);
  if (!clients.size && active) stop(active.id);
}

function setWindowsReady(on) { windowsReady = !!on; }

function ready(provider) {
  if (provider === "windows") return process.platform === "win32" && windowsReady;
  if (provider === "apple") return process.platform === "darwin" && !!helper && fs.existsSync(helper);
  return false;
}

function finish(session, event) {
  if (!session || active !== session) return;
  if (event) publish({ id: session.id, ...event });
  active = null;
  if (session.resolveDone) session.resolveDone();
}

function output(session, line) {
  let event;
  try { event = JSON.parse(line); } catch (_) { return; }
  if (!event || !["interim", "final", "error", "stopped"].includes(event.type)) return;
  if (event.type === "error" || event.type === "stopped") finish(session, event);
  else publish({ id: session.id, text: String(event.text || ""), type: event.type });
}

async function start(mode, language) {
  if (active) {
    const previous = active;
    stop(previous.id);
    await Promise.race([previous.done, new Promise((resolve) => setTimeout(resolve, 2000))]);
    if (active === previous) {
      if (previous.proc && !previous.proc.killed) previous.proc.kill();
      finish(previous, { type: "stopped" });
    }
  }
  const provider = process.platform === "win32" ? "windows" : process.platform === "darwin" ? "apple" : "";
  if (!provider || !ready(provider)) return { error: "nativeSpeechUnavailable", code: "nativeSpeechUnavailable" };
  let resolveDone;
  const done = new Promise((resolve) => { resolveDone = resolve; });
  const session = { id: crypto.randomBytes(12).toString("hex"), mode: mode === "handsfree" ? "handsfree" : mode === "assistant" ? "assistant" : "dictation", provider, proc: null, done, resolveDone };
  active = session;
  if (provider === "windows") {
    if (!meetings || !meetings.publicState().recorderReady) { active = null; return { error: "nativeSpeechUnavailable", code: "nativeSpeechUnavailable" }; }
    meetings.sendRecorder({ cmd: "speech-start", id: session.id, mode: session.mode, language: String(language || "fr-FR").slice(0, 20) });
  } else {
    let proc;
    try { proc = spawn(helper, ["speech", String(language || "fr-FR").slice(0, 20)], { stdio: ["pipe", "pipe", "pipe"], windowsHide: true }); }
    catch (_) { active = null; return { error: "nativeSpeechUnavailable", code: "nativeSpeechUnavailable" }; }
    session.proc = proc;
    let pending = "";
    proc.stdout.on("data", (buf) => {
      pending += buf.toString("utf8");
      const lines = pending.split(/\r?\n/); pending = lines.pop();
      for (const line of lines) output(session, line);
    });
    proc.stderr.on("data", (buf) => { session.stderr = (session.stderr + buf.toString("utf8")).slice(-1000); });
    proc.on("error", () => finish(session, { type: "error", code: "nativeSpeechUnavailable" }));
    proc.on("exit", (code) => {
      if (active === session) finish(session, { type: code === 0 ? "stopped" : "error", code: code === 0 ? "" : "nativeSpeechUnavailable" });
    });
  }
  publish({ id: session.id, type: "started", mode: session.mode });
  return { id: session.id };
}

function stop(id) {
  const session = active;
  if (!session || (id && id !== session.id)) return false;
  if (session.provider === "windows") meetings.sendRecorder({ cmd: "speech-stop", id: session.id });
  else if (session.proc && !session.proc.killed && session.proc.stdin.writable) {
    try { session.proc.stdin.write("stop\n"); } catch (_) {}
  }
  return true;
}

function event(data) {
  if (!data || !active || String(data.id || "") !== active.id) return false;
  const type = String(data.type || "");
  if (!["interim", "final", "error", "stopped"].includes(type)) return false;
  const event = { type, text: String(data.text || "").slice(0, 5000), code: String(data.code || "").slice(0, 60) };
  if (["error", "stopped"].includes(type)) finish(active, event);
  else publish({ id: active.id, ...event });
  return true;
}

function current() { return active ? { id: active.id, mode: active.mode } : null; }

module.exports = { configure, addClient, removeClient, setWindowsReady, ready, start, stop, event, current };
