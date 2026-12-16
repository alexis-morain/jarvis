// Sending e-mails through your own mail server (SMTP), with no extra library.
// Each call gets one E-mail connector's settings (server, port, security, login, sender) and its password;
// the password stays in MES_CLES.txt (connectors-store.js) and is never sent back to the page.
const net = require("net");
const tls = require("tls");
const crypto = require("crypto");

const EMAIL_RE = /^[^\s@<>",;:]+@[^\s@<>",;:]+\.[^\s@<>",;:]+$/;
const clean = (s, n) => String(s || "").replace(/[\r\n]+/g, " ").trim().slice(0, n || 200);

const DEFAULTS = { host: "", port: 465, security: "ssl", user: "", fromEmail: "", fromName: "" };
const ready = (c, password) => !!(c.host && c.fromEmail && (password || !c.user));
function cleanConf(b = {}) {
  const host = clean(b.host, 200).toLowerCase();
  if (!/^[a-z0-9.-]{3,200}$/.test(host)) return { error: "Indique l'adresse du serveur d'envoi (par exemple smtp.gmail.com)." };
  const port = Math.round(Number(b.port));
  if (!(port > 0 && port < 65536)) return { error: "Port invalide." };
  const security = ["ssl", "starttls", "none"].includes(b.security) ? b.security : "ssl";
  const fromEmail = clean(b.fromEmail, 200);
  if (!EMAIL_RE.test(fromEmail)) return { error: "Adresse d'expéditeur invalide." };
  return { host, port, security, user: clean(b.user, 200), fromEmail, fromName: clean(b.fromName, 100) };
}

// trusted certificates: Node's own list plus the Windows ones (antivirus or company mail filters add theirs there)
let CA = null;
function caList() {
  if (CA) return CA;
  try { CA = [...new Set([...tls.getCACertificates("default"), ...tls.getCACertificates("system")])]; } catch (_) { CA = undefined; }
  return CA;
}

function smtpSession(c, password) {
  let sock, buf = "", waiter = null;
  const lines = [];
  const onData = (d) => {
    buf += d.toString("utf8");
    let i;
    while ((i = buf.indexOf("\n")) >= 0) { lines.push(buf.slice(0, i).replace(/\r$/, "")); buf = buf.slice(i + 1); }
    if (waiter) waiter();
  };
  // one full reply (the last line is "250 ..." with a space after the code)
  const reply = () => new Promise((resolve, reject) => {
    const timer = setTimeout(() => { waiter = null; reject(new Error("Le serveur d'envoi ne répond pas.")); }, 30000);
    const check = () => {
      const end = lines.findIndex((l) => /^\d{3}( |$)/.test(l));
      if (end < 0) return;
      const got = lines.splice(0, end + 1);
      clearTimeout(timer); waiter = null;
      resolve({ code: Number(got[got.length - 1].slice(0, 3)), text: got.map((l) => l.slice(4)).join("\n") });
    };
    waiter = check;
    check();
  });
  const attach = (s) => { sock = s; s.on("data", onData); s.on("error", (e) => { lines.push("599 " + e.message); if (waiter) waiter(); }); };
  const send = (line) => sock.write(line + "\r\n");
  const cmd = async (line, ok) => {
    send(line);
    const r = await reply();
    if (!ok.includes(r.code)) { const e = new Error(r.text); e.code = r.code; throw e; }
    return r;
  };
  const open = () => new Promise((resolve, reject) => {
    const opts = { host: c.host, port: c.port, servername: c.host, ca: caList() };
    const s = c.security === "ssl" ? tls.connect(opts) : net.connect(opts);
    s.setTimeout(45000, () => s.destroy(new Error("Délai dépassé")));
    s.once(c.security === "ssl" ? "secureConnect" : "connect", () => resolve(s));
    s.once("error", reject);
  });
  const upgrade = () => new Promise((resolve, reject) => {
    sock.removeListener("data", onData);
    const s = tls.connect({ socket: sock, servername: c.host, ca: caList() }, () => resolve(s));
    s.once("error", reject);
    attach(s);
  });
  return { open, attach, reply, cmd, send, upgrade, close: () => { try { sock.end(); } catch (_) {} } };
}

const b64 = (s) => Buffer.from(s, "utf8").toString("base64");
const wrap76 = (s) => s.replace(/.{1,76}/g, "$&\r\n");
const encWord = (s) => (/^[\x20-\x7e]*$/.test(s) ? s : "=?UTF-8?B?" + b64(s) + "?=");
const addr = (email, name) => (name ? encWord(name.replace(/"/g, "")) + " <" + email + ">" : email);

function htmlToText(html) {
  return String(html || "")
    .replace(/<\s*br\s*\/?>/gi, "\n")
    .replace(/<\s*li[^>]*>/gi, "\n- ")
    .replace(/<\/(p|div|h[1-6]|ul|ol|li|blockquote)>/gi, "\n")
    .replace(/<a [^>]*href="([^"]+)"[^>]*>(.*?)<\/a>/gi, "$2 ($1)")
    .replace(/<[^>]+>/g, "")
    .replace(/&nbsp;/g, " ").replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/&quot;/g, '"').replace(/&#39;/g, "'").replace(/&amp;/g, "&")
    .replace(/\n{3,}/g, "\n\n").trim();
}

function buildMessage(c, to, cc, subject, html) {
  const boundary = "jarvis-" + crypto.randomBytes(12).toString("hex");
  const domain = (c.fromEmail.split("@")[1] || "jarvis.local").replace(/[^a-z0-9.-]/gi, "");
  const body = '<!DOCTYPE html><html><body style="font-family:Segoe UI,Arial,sans-serif;font-size:15px;line-height:1.5;color:#1d1b29">' + html + "</body></html>";
  const head = [
    "From: " + addr(c.fromEmail, c.fromName),
    "To: " + to.join(", "),
    ...(cc.length ? ["Cc: " + cc.join(", ")] : []),
    "Subject: " + encWord(subject),
    "Date: " + new Date().toUTCString().replace("GMT", "+0000"),
    "Message-ID: <" + crypto.randomBytes(16).toString("hex") + "@" + domain + ">",
    "MIME-Version: 1.0",
    'Content-Type: multipart/alternative; boundary="' + boundary + '"',
  ];
  return head.join("\r\n") + "\r\n\r\n" +
    "--" + boundary + "\r\nContent-Type: text/plain; charset=UTF-8\r\nContent-Transfer-Encoding: base64\r\n\r\n" + wrap76(b64(htmlToText(html))) +
    "--" + boundary + "\r\nContent-Type: text/html; charset=UTF-8\r\nContent-Transfer-Encoding: base64\r\n\r\n" + wrap76(b64(body)) +
    "--" + boundary + "--\r\n";
}

function friendly(e) {
  const m = String(e && e.message || e);
  if (/certificate|self.signed/i.test(m)) return "Le certificat du serveur d'envoi n'est pas reconnu. Si ton antivirus analyse les e-mails (Avast, AVG…), choisis STARTTLS avec le port 587 ; sinon vérifie l'adresse du serveur.";
  if (e && (e.code === 535 || e.code === 534 || e.code === 530 || /auth/i.test(m) && e.code >= 500)) return "Le serveur refuse l'identifiant ou le mot de passe. Pour Gmail ou Outlook, il faut un « mot de passe d'application ».";
  if (/ENOTFOUND|EAI_AGAIN/.test(m)) return "Serveur d'envoi introuvable : vérifie son adresse (et ta connexion).";
  if (/ECONNREFUSED|ETIMEDOUT|Délai|ne répond pas/.test(m)) return "Le serveur d'envoi ne répond pas sur ce port : vérifie le port et la sécurité (465 = SSL, 587 = STARTTLS).";
  if (/wrong version number|SSL/i.test(m)) return "Mauvaise sécurité pour ce port : essaie STARTTLS avec le port 587, ou SSL avec le port 465.";
  if (e && e.code >= 500 && e.code < 600) return "Le serveur d'envoi refuse le message : " + m.slice(0, 200);
  return "Envoi impossible : " + m.slice(0, 200);
}

const parseList = (v) => (Array.isArray(v) ? v : String(v || "").split(/[,;\s]+/)).map((x) => clean(x, 200)).filter(Boolean);

async function send(conf, password, { to, cc, subject, html } = {}) {
  const c = { ...DEFAULTS, ...conf };
  if (!c.host || !c.fromEmail) return { error: "Configure d'abord le serveur d'envoi dans Réglages > Services." };
  const rto = parseList(to), rcc = parseList(cc);
  const bad = [...rto, ...rcc].find((x) => !EMAIL_RE.test(x));
  if (bad) return { error: "Adresse invalide : " + bad };
  if (!rto.length) return { error: "Ajoute au moins un destinataire." };
  if (rto.length + rcc.length > 50) return { error: "Trop de destinataires (50 au maximum)." };
  const s = smtpSession(c, password);
  try {
    s.attach(await s.open());
    let r = await s.reply();
    if (r.code !== 220) throw Object.assign(new Error(r.text), { code: r.code });
    let ehlo = await s.cmd("EHLO jarvis.local", [250]);
    if (c.security === "starttls") {
      await s.cmd("STARTTLS", [220]);
      await s.upgrade();
      ehlo = await s.cmd("EHLO jarvis.local", [250]);
    }
    if (c.user) {
      if (!password) return { error: "Le mot de passe du serveur d'envoi manque : ajoute-le dans les réglages." };
      if (/AUTH[ =][^\n]*PLAIN/i.test(ehlo.text)) await s.cmd("AUTH PLAIN " + b64("\0" + c.user + "\0" + password), [235]);
      else { await s.cmd("AUTH LOGIN", [334]); await s.cmd(b64(c.user), [334]); await s.cmd(b64(password), [235]); }
    }
    await s.cmd("MAIL FROM:<" + c.fromEmail + ">", [250]);
    for (const x of [...rto, ...rcc]) await s.cmd("RCPT TO:<" + x + ">", [250, 251]);
    await s.cmd("DATA", [354]);
    const msg = buildMessage(c, rto, rcc, clean(subject, 250) || "(sans objet)", String(html || "").slice(0, 2000000));
    await s.cmd(msg.replace(/\r\n\./g, "\r\n..") + "\r\n.", [250]);
    s.send("QUIT");
    s.close();
    return { ok: true, message: "E-mail envoyé à " + [...rto, ...rcc].join(", ") + "." };
  } catch (e) {
    s.close();
    return { error: friendly(e) };
  }
}

module.exports = { DEFAULTS, ready, cleanConf, send };
