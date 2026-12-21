// One-click connection to a remote MCP server (#545): OAuth 2.1 as the MCP specification asks for it.
// Discovery (RFC 9728, then 8414), automatic registration (RFC 7591), authorization code with PKCE, a
// return address on this computer, then refresh. Nothing here is written to disk: mcp.js keeps the
// settings, and the tokens in MES_CLES.txt. Port of mcp-oauth.js.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use base64::Engine;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

const PENDING_MS: i64 = 10 * 60000;
const NET_MS: u64 = 20000;
pub const NO_CLICK: &str = "Ce service ne propose pas la connexion en un clic.";
pub const REFUSED: &str = "Le service a refusé la connexion.";

#[derive(Debug, Clone)]
pub struct OAuthError {
    pub message: String,
    pub code: String,
    pub detail: String,
}

impl OAuthError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            code: "oauth".to_owned(),
            detail: String::new(),
        }
    }
    fn with_code(message: impl Into<String>, code: &str, detail: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            code: code.to_owned(),
            detail: detail.into(),
        }
    }
}

struct Pending {
    verifier: String,
    meta: Value,
    client: Value,
    redirect: String,
    target: Value,
    at: i64,
    status: String,
    error: String,
    server_id: String,
}

fn pending() -> &'static Mutex<HashMap<String, Pending>> {
    static P: OnceLock<Mutex<HashMap<String, Pending>>> = OnceLock::new();
    P.get_or_init(|| Mutex::new(HashMap::new()))
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn b64url(bytes: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

fn random_b64url(n: usize) -> String {
    let mut buf = vec![0u8; n];
    let _ = getrandom::getrandom(&mut buf);
    b64url(&buf)
}

/// A server's metadata chooses the next addresses: https only (or this computer, for tests).
fn safe(u: &str) -> Option<url::Url> {
    let x = url::Url::parse(u).ok()?;
    if x.scheme() == "https" {
        return Some(x);
    }
    if x.scheme() == "http" {
        let h = x.host_str().unwrap_or("");
        if ["localhost", "127.0.0.1", "[::1]"].contains(&h) {
            return Some(x);
        }
    }
    None
}

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(Duration::from_millis(NET_MS))
        .build()
        .unwrap_or_default()
}

async fn get_json(url: &str) -> Option<Value> {
    safe(url)?;
    let res = client()
        .get(url)
        .header("Accept", "application/json")
        .send()
        .await
        .ok()?;
    if !res.status().is_success() {
        return None;
    }
    res.json().await.ok()
}

/// Finds the authorization server's metadata (RFC 9728, then 8414).
pub async fn discover(server_url: &str) -> Result<Value, OAuthError> {
    let u = url::Url::parse(server_url).map_err(|_| OAuthError::new(NO_CLICK))?;
    let p = u.path().trim_end_matches('/').to_owned();
    let mut hint = String::new();
    let res = client()
        .post(server_url)
        .header("Content-Type", "application/json")
        .header("Accept", "application/json, text/event-stream")
        .body("{}")
        .send()
        .await
        .map_err(|_| {
            OAuthError::with_code(
                "Impossible de joindre ce service (vérifie ta connexion).",
                "network",
                "",
            )
        })?;
    if let Some(wa) = res
        .headers()
        .get("www-authenticate")
        .and_then(|v| v.to_str().ok())
    {
        let re = regex::Regex::new(r#"(?i)resource_metadata="?([^",\s]+)"#).unwrap();
        if let Some(c) = re.captures(wa) {
            hint = c.get(1).map(|m| m.as_str().to_owned()).unwrap_or_default();
        }
    }
    let origin = u.origin().ascii_serialization();
    let mut res = Value::Null;
    if !hint.is_empty() {
        res = get_json(&hint).await.unwrap_or(Value::Null);
    }
    if res.is_null() && !p.is_empty() {
        res = get_json(&format!("{origin}/.well-known/oauth-protected-resource{p}"))
            .await
            .unwrap_or(Value::Null);
    }
    if res.is_null() {
        res = get_json(&format!("{origin}/.well-known/oauth-protected-resource"))
            .await
            .unwrap_or(Value::Null);
    }
    let issuer = res
        .get("authorization_servers")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .and_then(Value::as_str)
        .map(str::to_owned)
        .unwrap_or_else(|| origin.clone());
    let Some(a) = safe(&issuer) else {
        return Err(OAuthError::new(NO_CLICK));
    };
    let ap = a.path().trim_end_matches('/').to_owned();
    let aorigin = a.origin().ascii_serialization();
    let mut meta = get_json(&format!(
        "{aorigin}/.well-known/oauth-authorization-server{ap}"
    ))
    .await;
    if meta.is_none() {
        meta = get_json(&format!("{aorigin}/.well-known/openid-configuration{ap}")).await;
    }
    if meta.is_none() {
        meta = get_json(&format!("{aorigin}{ap}/.well-known/openid-configuration")).await;
    }
    if meta.is_none() && !ap.is_empty() {
        meta = get_json(&format!("{aorigin}/.well-known/oauth-authorization-server")).await;
    }
    let meta = meta.ok_or_else(|| OAuthError::new(NO_CLICK))?;
    let authorize = meta
        .get("authorization_endpoint")
        .and_then(Value::as_str)
        .unwrap_or("");
    let token = meta
        .get("token_endpoint")
        .and_then(Value::as_str)
        .unwrap_or("");
    if safe(authorize).is_none() || safe(token).is_none() {
        return Err(OAuthError::new(NO_CLICK));
    }
    if let Some(methods) = meta
        .get("code_challenge_methods_supported")
        .and_then(Value::as_array)
    {
        if !methods.iter().any(|m| m.as_str() == Some("S256")) {
            return Err(OAuthError::new(NO_CLICK));
        }
    }
    let mut scopes: Vec<String> = res
        .get("scopes_supported")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .filter(|s| !s.is_empty() && s.chars().all(|c| ('\u{21}'..='\u{7e}').contains(&c)))
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    if !scopes.is_empty()
        && !scopes.iter().any(|s| s == "offline_access")
        && meta
            .get("scopes_supported")
            .and_then(Value::as_array)
            .map(|a| a.iter().any(|s| s.as_str() == Some("offline_access")))
            .unwrap_or(false)
    {
        scopes.push("offline_access".to_owned());
    }
    Ok(json!({
        "issuer": meta.get("issuer").and_then(Value::as_str).unwrap_or(&issuer),
        "authorize": authorize,
        "token": token,
        "register": meta.get("registration_endpoint").and_then(Value::as_str).and_then(safe).map(|u| u.to_string()).unwrap_or_default(),
        "revoke": meta.get("revocation_endpoint").and_then(Value::as_str).and_then(safe).map(|u| u.to_string()).unwrap_or_default(),
        "iss": meta.get("authorization_response_iss_parameter_supported") == Some(&Value::Bool(true)),
        "resource": res.get("resource").and_then(Value::as_str).unwrap_or(server_url),
        "scope": scopes.join(" "),
    }))
}

async fn register(meta: &Value, redirect: &str) -> Result<Value, OAuthError> {
    let Some(url) = meta
        .get("register")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    else {
        return Err(OAuthError::new(NO_CLICK));
    };
    let body = json!({
        "client_name": "Jarvis",
        "redirect_uris": [redirect],
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "token_endpoint_auth_method": "none",
    });
    let res = client()
        .post(url)
        .header("Content-Type", "application/json")
        .header("Accept", "application/json")
        .json(&body)
        .send()
        .await;
    let (ok, c) = match res {
        Ok(r) => {
            let status = r.status();
            let j: Value = r.json().await.unwrap_or_else(|_| json!({}));
            (status.is_success(), j)
        }
        Err(_) => (false, json!({})),
    };
    let client_id = c.get("client_id").and_then(Value::as_str).unwrap_or("");
    if !ok || client_id.is_empty() {
        return Err(OAuthError::with_code(
            REFUSED,
            "oauth",
            "registration failed",
        ));
    }
    let secret = c
        .get("client_secret")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let method = c
        .get("token_endpoint_auth_method")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .unwrap_or_else(|| {
            if secret.is_empty() {
                "none".to_owned()
            } else {
                "client_secret_basic".to_owned()
            }
        });
    Ok(json!({ "id": client_id, "secret": secret, "method": method }))
}

/// Starts a connection; returns `{ state, url }` to open in the browser.
pub async fn start(server_url: &str, redirect: &str, target: &Value) -> Result<Value, OAuthError> {
    {
        let mut map = pending().lock().unwrap();
        map.retain(|_, p| now_ms() - p.at <= PENDING_MS);
    }
    let meta = discover(server_url).await?;
    let client = register(&meta, redirect).await?;
    let state = random_b64url(24);
    let verifier = random_b64url(48);
    let authorize = meta.get("authorize").and_then(Value::as_str).unwrap_or("");
    let mut u = url::Url::parse(authorize).map_err(|_| OAuthError::new(NO_CLICK))?;
    let challenge = b64url(&Sha256::digest(verifier.as_bytes()));
    let resource = meta
        .get("resource")
        .and_then(Value::as_str)
        .unwrap_or(server_url);
    let scope = meta.get("scope").and_then(Value::as_str).unwrap_or("");
    {
        let mut q = u.query_pairs_mut();
        q.append_pair("response_type", "code");
        q.append_pair(
            "client_id",
            client.get("id").and_then(Value::as_str).unwrap_or(""),
        );
        q.append_pair("redirect_uri", redirect);
        q.append_pair("state", &state);
        q.append_pair("code_challenge", &challenge);
        q.append_pair("code_challenge_method", "S256");
        q.append_pair("resource", resource);
        if !scope.is_empty() {
            q.append_pair("scope", scope);
        }
    }
    pending().lock().unwrap().insert(
        state.clone(),
        Pending {
            verifier,
            meta,
            client,
            redirect: redirect.to_owned(),
            target: target.clone(),
            at: now_ms(),
            status: "waiting".to_owned(),
            error: String::new(),
            server_id: String::new(),
        },
    );
    Ok(json!({ "state": state, "url": u.to_string() }))
}

async fn token_request(
    o: &Value,
    secret: &str,
    params: &[(&str, String)],
) -> Result<Value, OAuthError> {
    let mut form: Vec<(String, String)> = params
        .iter()
        .map(|(k, v)| ((*k).to_owned(), v.clone()))
        .collect();
    form.push((
        "resource".to_owned(),
        o.get("resource")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
    ));
    let token = o.get("token").and_then(Value::as_str).unwrap_or("");
    let client_id = o.get("clientId").and_then(Value::as_str).unwrap_or("");
    let mut req = client().post(token);
    if !secret.is_empty() && o.get("method").and_then(Value::as_str) == Some("client_secret_basic")
    {
        let raw = format!("{}:{}", urlencoding(client_id), urlencoding(secret));
        req = req.header(
            "Authorization",
            format!(
                "Basic {}",
                base64::engine::general_purpose::STANDARD.encode(raw)
            ),
        );
    } else {
        form.push(("client_id".to_owned(), client_id.to_owned()));
        if !secret.is_empty() {
            form.push(("client_secret".to_owned(), secret.to_owned()));
        }
    }
    let res = req
        .header("Accept", "application/json")
        .form(&form)
        .send()
        .await
        .map_err(|_| {
            OAuthError::with_code(
                "Impossible de joindre ce service (vérifie ta connexion).",
                "network",
                "",
            )
        })?;
    let status = res.status();
    let j: Value = res.json().await.unwrap_or_else(|_| json!({}));
    let access = j.get("access_token").and_then(Value::as_str).unwrap_or("");
    if !status.is_success() || access.is_empty() {
        let code = if status.as_u16() >= 500 || status.as_u16() == 429 {
            "network"
        } else {
            "denied"
        };
        return Err(OAuthError::with_code(
            REFUSED,
            code,
            format!(
                "token {} {}",
                status.as_u16(),
                j.get("error").and_then(Value::as_str).unwrap_or("")
            ),
        ));
    }
    let expires_in = j.get("expires_in").and_then(Value::as_f64).unwrap_or(0.0);
    Ok(json!({
        "access": access,
        "refresh": j.get("refresh_token").and_then(Value::as_str).unwrap_or(""),
        "expiresAt": if expires_in > 0.0 { now_ms() + (expires_in * 1000.0) as i64 } else { 0 },
    }))
}

/// What the caller must save once the browser came back.
pub struct Finished {
    pub target: Value,
    pub oauth: Value,
    pub secret: String,
    pub tokens: Value,
}

/// The browser came back; exchanges the code for tokens.
pub async fn finish(query: &HashMap<String, String>) -> Result<Finished, OAuthError> {
    let state = query.get("state").cloned().unwrap_or_default();
    let p = {
        let map = pending().lock().unwrap();
        map.get(&state)
            .filter(|p| p.status == "waiting" && now_ms() - p.at <= PENDING_MS)
            .map(|p| {
                (
                    p.verifier.clone(),
                    p.meta.clone(),
                    p.client.clone(),
                    p.redirect.clone(),
                    p.target.clone(),
                )
            })
    };
    let Some((verifier, meta, client, redirect, target)) = p else {
        return Err(OAuthError::new(
            "Cette demande de connexion a expiré. Relance-la depuis Jarvis.",
        ));
    };
    if let Some(p) = pending().lock().unwrap().get_mut(&state) {
        p.status = "working".to_owned();
    }
    if let Some(err) = query.get("error") {
        let message = if err == "access_denied" {
            "Tu as refusé la connexion."
        } else {
            REFUSED
        };
        mark_error(&state, message);
        return Err(OAuthError::new(message));
    }
    let iss = query.get("iss").cloned().unwrap_or_default();
    let meta_iss = meta.get("iss") == Some(&Value::Bool(true));
    let meta_issuer = meta.get("issuer").and_then(Value::as_str).unwrap_or("");
    let wrong_iss = if !iss.is_empty() {
        iss != meta_issuer
    } else {
        meta_iss
    };
    if wrong_iss {
        mark_error(&state, REFUSED);
        return Err(OAuthError::new(REFUSED));
    }
    let Some(code) = query.get("code").filter(|c| !c.is_empty()) else {
        mark_error(&state, REFUSED);
        return Err(OAuthError::new(REFUSED));
    };
    let oauth = json!({
        "clientId": client.get("id").cloned().unwrap_or(json!("")),
        "method": client.get("method").cloned().unwrap_or(json!("none")),
        "token": meta.get("token").cloned().unwrap_or(json!("")),
        "revoke": meta.get("revoke").cloned().unwrap_or(json!("")),
        "resource": meta.get("resource").cloned().unwrap_or(json!("")),
    });
    let secret = client
        .get("secret")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let tokens = token_request(
        &oauth,
        &secret,
        &[
            ("grant_type", "authorization_code".to_owned()),
            ("code", code.clone()),
            ("redirect_uri", redirect),
            ("code_verifier", verifier),
        ],
    )
    .await;
    match tokens {
        Ok(tokens) => Ok(Finished {
            target,
            oauth,
            secret,
            tokens,
        }),
        Err(e) => {
            mark_error(&state, &e.message);
            Err(e)
        }
    }
}

/// The caller saved the server: the state is done.
pub fn mark_done(state: &str, server_id: &str) {
    if let Some(p) = pending().lock().unwrap().get_mut(state) {
        p.status = "done".to_owned();
        p.server_id = server_id.to_owned();
    }
}

/// The caller could not save: the state is an error.
pub fn mark_error(state: &str, message: &str) {
    if let Some(p) = pending().lock().unwrap().get_mut(state) {
        p.status = "error".to_owned();
        p.error = message.to_owned();
    }
}

/// The progress of a connection, for the page.
pub fn progress(state: &str) -> Value {
    let map = pending().lock().unwrap();
    match map.get(state) {
        Some(p) if !(p.status == "waiting" && now_ms() - p.at > PENDING_MS) => json!({
            "status": if p.status == "working" { "waiting" } else { &p.status },
            "error": p.error,
            "id": p.server_id,
        }),
        _ => {
            json!({ "status": "error", "error": "Cette demande de connexion a expiré. Relance-la depuis Jarvis." })
        }
    }
}

/// Renews an access token.
pub async fn refresh(oauth: &Value, secret: &str, token: &str) -> Result<Value, OAuthError> {
    token_request(
        oauth,
        secret,
        &[
            ("grant_type", "refresh_token".to_owned()),
            ("refresh_token", token.to_owned()),
        ],
    )
    .await
}

/// Tells the service to forget the connection (best effort).
pub fn revoke(oauth: &Value, secret: &str, token: &str) {
    let revoke_url = oauth.get("revoke").and_then(Value::as_str).unwrap_or("");
    if revoke_url.is_empty() || token.is_empty() {
        return;
    }
    let mut form = vec![
        ("token".to_owned(), token.to_owned()),
        (
            "client_id".to_owned(),
            oauth
                .get("clientId")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned(),
        ),
    ];
    if !secret.is_empty() {
        form.push(("client_secret".to_owned(), secret.to_owned()));
    }
    let url = revoke_url.to_owned();
    tokio::spawn(async move {
        let _ = client()
            .post(url)
            .timeout(Duration::from_secs(5))
            .form(&form)
            .send()
            .await;
    });
}

fn urlencoding(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_keeps_safe_addresses() {
        assert!(safe("https://x.test/a").is_some());
        assert!(safe("http://localhost:3000/a").is_some());
        assert!(safe("http://x.test/a").is_none());
        assert!(safe("ftp://x.test").is_none());
    }

    #[test]
    fn makes_a_random_url_safe_token() {
        let a = random_b64url(24);
        let b = random_b64url(24);
        assert_ne!(a, b);
        assert!(a
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
    }
}
