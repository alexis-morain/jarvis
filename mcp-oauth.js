// One-click connection to a remote MCP server (#545): OAuth 2.1 as the MCP specification asks for it.
// Discovery (RFC 9728, then 8414), automatic registration (RFC 7591), authorization code with PKCE, a return address on
// this computer, then refresh. Nothing here is written to disk: mcp.js keeps the settings, and the tokens in MES_CLES.txt.
const crypto = require("crypto");

const PENDING_MS = 10 * 60000;    // the user has this long to accept in the browser
const NET_MS = 20000;
const pending = new Map();        // state -> { verifier, meta, client, redirect, target, at, status, error, serverId }

// detail: for the log only, never a token
class OAuthError extends Error { constructor(message, code, detail) { super(message); this.code = code || "oauth"; this.detail = detail || ""; } }
const NO_CLICK = "Ce service ne propose pas la connexion en un clic.", REFUSED = "Le service a refusé la connexion.";

// a server's metadata chooses the next addresses: https only (or this computer, for tests and local servers)
const safe = (u) => { try { const x = new URL(String(u)); return x.protocol === "https:" || (x.protocol === "http:" && ["localhost", "127.0.0.1", "[::1]"].includes(x.hostname)) ? x.href : ""; } catch (_) { return ""; } };

async function get(url) {
  if (!safe(url)) return null;
  try {
    const r = await fetch(url, { headers: { Accept: "application/json" }, signal: AbortSignal.timeout(NET_MS) });
    return r.ok ? await r.json() : null;
  } catch (_) { return null; }
}

async function discover(serverUrl) {
  const u = new URL(serverUrl), p = u.pathname.replace(/\/+$/, "");
  let hint = "";
  try {
    const r = await fetch(serverUrl, { method: "POST", headers: { "Content-Type": "application/json", Accept: "application/json, text/event-stream" }, body: "{}", signal: AbortSignal.timeout(NET_MS) });
    hint = ((r.headers.get("www-authenticate") || "").match(/resource_metadata="?([^",\s]+)/i) || [])[1] || "";
    if (r.body) r.body.cancel().catch(() => {});
  } catch (_) { throw new OAuthError("Impossible de joindre ce service (vérifie ta connexion).", "network"); }
  const res = (hint && (await get(hint))) || (p && (await get(u.origin + "/.well-known/oauth-protected-resource" + p))) || (await get(u.origin + "/.well-known/oauth-protected-resource")) || {};
  const issuer = (Array.isArray(res.authorization_servers) && res.authorization_servers[0]) || u.origin;
  if (!safe(issuer)) throw new OAuthError(NO_CLICK);
  const a = new URL(issuer), ap = a.pathname.replace(/\/+$/, "");
  const meta = (await get(a.origin + "/.well-known/oauth-authorization-server" + ap)) || (await get(a.origin + "/.well-known/openid-configuration" + ap))
    || (await get(a.origin + ap + "/.well-known/openid-configuration")) || (ap && (await get(a.origin + "/.well-known/oauth-authorization-server")));
  if (!meta || !safe(meta.authorization_endpoint) || !safe(meta.token_endpoint)) throw new OAuthError(NO_CLICK);
  if (Array.isArray(meta.code_challenge_methods_supported) && !meta.code_challenge_methods_supported.includes("S256")) throw new OAuthError(NO_CLICK);
  const scopes = Array.isArray(res.scopes_supported) ? res.scopes_supported.filter((s) => typeof s === "string" && /^[\x21-\x7e]+$/.test(s)) : [];
  // without it, some services give no refresh token: the user would have to accept again within hours
  if (scopes.length && !scopes.includes("offline_access") && (meta.scopes_supported || []).includes("offline_access")) scopes.push("offline_access");
  return {
    issuer: String(meta.issuer || issuer), authorize: meta.authorization_endpoint, token: meta.token_endpoint, register: safe(meta.registration_endpoint),
    revoke: safe(meta.revocation_endpoint), iss: meta.authorization_response_iss_parameter_supported === true,
    resource: typeof res.resource === "string" ? res.resource : serverUrl, scope: scopes.join(" "),
  };
}

async function register(meta, redirect) {
  if (!meta.register) throw new OAuthError(NO_CLICK);
  let r, c = {};
  try {
    r = await fetch(meta.register, {
      method: "POST", headers: { "Content-Type": "application/json", Accept: "application/json" }, signal: AbortSignal.timeout(NET_MS),
      body: JSON.stringify({ client_name: "Jarvis", redirect_uris: [redirect], grant_types: ["authorization_code", "refresh_token"], response_types: ["code"], token_endpoint_auth_method: "none" }),
    });
    c = await r.json();
  } catch (_) {}
  if (!r || !r.ok || !c.client_id) throw new OAuthError(REFUSED, "oauth", "registration " + (r ? r.status : "no answer"));
  return { id: String(c.client_id), secret: c.client_secret ? String(c.client_secret) : "", method: c.token_endpoint_auth_method || (c.client_secret ? "client_secret_basic" : "none") };
}

// target: what mcp.js must save once accepted ({ id } of a server to reconnect, or { name, url, service } of a new one)
async function start(serverUrl, redirect, target) {
  for (const [k, p] of pending) if (Date.now() - p.at > PENDING_MS) pending.delete(k);
  const meta = await discover(serverUrl);
  const client = await register(meta, redirect);
  const state = crypto.randomBytes(24).toString("base64url"), verifier = crypto.randomBytes(48).toString("base64url");
  const u = new URL(meta.authorize);
  const q = { response_type: "code", client_id: client.id, redirect_uri: redirect, state, code_challenge: crypto.createHash("sha256").update(verifier).digest("base64url"), code_challenge_method: "S256", resource: meta.resource };
  if (meta.scope) q.scope = meta.scope;
  for (const [k, v] of Object.entries(q)) u.searchParams.set(k, v);
  pending.set(state, { verifier, meta, client, redirect, target, at: Date.now(), status: "waiting", error: "", serverId: "" });
  return { state, url: u.href };
}

async function tokenRequest(o, secret, params) {
  const h = { "Content-Type": "application/x-www-form-urlencoded", Accept: "application/json" };
  const body = new URLSearchParams({ ...params, resource: o.resource });
  if (secret && o.method === "client_secret_basic") h.Authorization = "Basic " + Buffer.from(encodeURIComponent(o.clientId) + ":" + encodeURIComponent(secret)).toString("base64");
  else { body.set("client_id", o.clientId); if (secret) body.set("client_secret", secret); }
  let r, j = {};
  try { r = await fetch(o.token, { method: "POST", headers: h, body, signal: AbortSignal.timeout(NET_MS) }); }
  catch (_) { throw new OAuthError("Impossible de joindre ce service (vérifie ta connexion).", "network"); }
  try { j = await r.json(); } catch (_) {}
  if (!r.ok || !j.access_token) throw new OAuthError(REFUSED, r.status >= 500 || r.status === 429 ? "network" : "denied", "token " + r.status + " " + String(j.error || "").slice(0, 60));
  return { access: String(j.access_token), refresh: j.refresh_token ? String(j.refresh_token) : "", expiresAt: Number(j.expires_in) > 0 ? Date.now() + Number(j.expires_in) * 1000 : 0 };
}

// The browser came back. Returns what to save: { target, oauth (not secret), secret, tokens }; a state serves only once.
async function finish(query, save) {
  const p = pending.get(String(query.get("state") || ""));
  if (!p || p.status !== "waiting" || Date.now() - p.at > PENDING_MS) return { error: "Cette demande de connexion a expiré. Relance-la depuis Jarvis." };
  p.status = "working";
  try {
    if (query.get("error")) throw new OAuthError(query.get("error") === "access_denied" ? "Tu as refusé la connexion." : REFUSED, "oauth", "authorize " + String(query.get("error")).replace(/[^\w.-]/g, "").slice(0, 60));
    // another service must not be able to pass its answer off as this one's (RFC 9207)
    if (query.get("iss") ? query.get("iss") !== p.meta.issuer : p.meta.iss) throw new OAuthError(REFUSED, "oauth", "wrong iss");
    if (!query.get("code")) throw new OAuthError(REFUSED, "oauth", "no code");
    const oauth = { clientId: p.client.id, method: p.client.method, token: p.meta.token, revoke: p.meta.revoke, resource: p.meta.resource };
    const tokens = await tokenRequest(oauth, p.client.secret, { grant_type: "authorization_code", code: query.get("code"), redirect_uri: p.redirect, code_verifier: p.verifier });
    const r = await save({ target: p.target, oauth, secret: p.client.secret, tokens });
    if (r.error) throw new OAuthError(r.error);
    p.status = "done"; p.serverId = r.id;
    return { ok: true, name: r.name };
  } catch (e) {
    p.status = "error"; p.error = e instanceof OAuthError ? e.message : REFUSED;
    console.error("[Jarvis] Connexion à un service :", e.detail || e.message);
    return { error: p.error };
  } finally { p.verifier = ""; }
}

const progress = (state) => { const p = pending.get(String(state)); return !p || (p.status === "waiting" && Date.now() - p.at > PENDING_MS) ? { status: "error", error: "Cette demande de connexion a expiré. Relance-la depuis Jarvis." } : { status: p.status === "working" ? "waiting" : p.status, error: p.error, id: p.serverId }; };
const refresh = (oauth, secret, token) => tokenRequest(oauth, secret, { grant_type: "refresh_token", refresh_token: token });

// "Débrancher": tells the service to forget the connection (best effort, not awaited)
function revoke(oauth, secret, token) {
  if (!oauth.revoke || !token) return;
  const body = new URLSearchParams({ token, client_id: oauth.clientId, ...(secret ? { client_secret: secret } : {}) });
  fetch(oauth.revoke, { method: "POST", body, signal: AbortSignal.timeout(5000) }).catch(() => {});
}

module.exports = { start, finish, progress, refresh, revoke, discover, OAuthError, _test: { pending } };
