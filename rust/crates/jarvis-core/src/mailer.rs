// Sending e-mails through your own mail server (SMTP), with no extra library. Each call gets one
// E-mail connector's settings (server, port, security, login, sender) and its password; the password
// stays in MES_CLES.txt (connectors-store.js) and is never sent back to the page. Port of mailer.js.

use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

use base64::Engine;
use regex::Regex;
use serde_json::{json, Value};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf};
use tokio::net::TcpStream;
use tokio_rustls::rustls::pki_types::ServerName;
use tokio_rustls::rustls::{ClientConfig, RootCertStore};
use tokio_rustls::TlsConnector;

pub const DEFAULTS_PORT: u16 = 465;
pub const DEFAULTS_SECURITY: &str = "ssl";

fn email_re() -> Regex {
    Regex::new(r#"^[^\s@<>",;:]+@[^\s@<>",;:]+\.[^\s@<>",;:]+$"#).unwrap()
}

fn clean(s: &str, n: usize) -> String {
    Regex::new(r"[\r\n]+")
        .unwrap()
        .replace_all(s, " ")
        .trim()
        .chars()
        .take(n)
        .collect()
}

/// The default settings of a fresh E-mail connector.
pub fn defaults() -> Value {
    json!({ "host": "", "port": DEFAULTS_PORT, "security": DEFAULTS_SECURITY, "user": "", "fromEmail": "", "fromName": "" })
}

/// True when the connector is ready to send (mailer.js `ready`).
pub fn ready(c: &Value, password: &str) -> bool {
    let host = c.get("host").and_then(Value::as_str).unwrap_or("");
    let from = c.get("fromEmail").and_then(Value::as_str).unwrap_or("");
    let user = c.get("user").and_then(Value::as_str).unwrap_or("");
    !host.is_empty() && !from.is_empty() && (!password.is_empty() || user.is_empty())
}

/// Validates the sending server's settings (mailer.js `cleanConf`).
pub fn clean_conf(b: &Value) -> Result<Value, String> {
    let host = clean(b.get("host").and_then(Value::as_str).unwrap_or(""), 200).to_lowercase();
    if !Regex::new(r"^[a-z0-9.-]{3,200}$").unwrap().is_match(&host) {
        return Err(
            "Indique l'adresse du serveur d'envoi (par exemple smtp.gmail.com).".to_owned(),
        );
    }
    let port = b
        .get("port")
        .and_then(|v| v.as_f64())
        .map(|f| f.round() as i64)
        .unwrap_or(0);
    if !(1..65536).contains(&port) {
        return Err("Port invalide.".to_owned());
    }
    let security = match b.get("security").and_then(Value::as_str) {
        Some(s) if ["ssl", "starttls", "none"].contains(&s) => s.to_owned(),
        _ => "ssl".to_owned(),
    };
    let from_email = clean(
        b.get("fromEmail").and_then(Value::as_str).unwrap_or(""),
        200,
    );
    if !email_re().is_match(&from_email) {
        return Err("Adresse d'expéditeur invalide.".to_owned());
    }
    Ok(json!({
        "host": host,
        "port": port,
        "security": security,
        "user": clean(b.get("user").and_then(Value::as_str).unwrap_or(""), 200),
        "fromEmail": from_email,
        "fromName": clean(b.get("fromName").and_then(Value::as_str).unwrap_or(""), 100),
    }))
}

#[derive(Debug, Clone)]
pub struct MailError {
    pub message: String,
    pub code: u16,
}

impl MailError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            code: 0,
        }
    }
    fn with_code(message: impl Into<String>, code: u16) -> Self {
        Self {
            message: message.into(),
            code,
        }
    }
}

enum Stream {
    Plain(TcpStream),
    Tls(Box<tokio_rustls::client::TlsStream<TcpStream>>),
}

impl AsyncRead for Stream {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        match &mut *self {
            Stream::Plain(s) => Pin::new(s).poll_read(cx, buf),
            Stream::Tls(s) => Pin::new(s).poll_read(cx, buf),
        }
    }
}

impl AsyncWrite for Stream {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        match &mut *self {
            Stream::Plain(s) => Pin::new(s).poll_write(cx, buf),
            Stream::Tls(s) => Pin::new(s).poll_write(cx, buf),
        }
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match &mut *self {
            Stream::Plain(s) => Pin::new(s).poll_flush(cx),
            Stream::Tls(s) => Pin::new(s).poll_flush(cx),
        }
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match &mut *self {
            Stream::Plain(s) => Pin::new(s).poll_shutdown(cx),
            Stream::Tls(s) => Pin::new(s).poll_shutdown(cx),
        }
    }
}

struct Session {
    stream: Stream,
    lines: Vec<String>,
    buf: String,
}

fn is_final_line(l: &str) -> bool {
    let b = l.as_bytes();
    b.len() >= 3
        && b[0].is_ascii_digit()
        && b[1].is_ascii_digit()
        && b[2].is_ascii_digit()
        && (b.len() == 3 || b[3] == b' ')
}

impl Session {
    async fn fill(&mut self) -> std::io::Result<usize> {
        let mut chunk = [0u8; 4096];
        let n = self.stream.read(&mut chunk).await?;
        if n == 0 {
            return Ok(0);
        }
        self.buf.push_str(&String::from_utf8_lossy(&chunk[..n]));
        while let Some(i) = self.buf.find('\n') {
            let line = self.buf[..i].trim_end_matches('\r').to_owned();
            self.buf.drain(..=i);
            self.lines.push(line);
        }
        Ok(n)
    }

    async fn reply(&mut self) -> Result<(u16, String), MailError> {
        loop {
            if let Some(pos) = self.lines.iter().position(|l| is_final_line(l)) {
                let got: Vec<String> = self.lines.drain(..=pos).collect();
                let code = got.last().map(|l| l[..3].parse().unwrap_or(0)).unwrap_or(0);
                let text = got
                    .iter()
                    .map(|l| if l.len() >= 4 { &l[4..] } else { "" })
                    .collect::<Vec<_>>()
                    .join("\n");
                return Ok((code, text));
            }
            let n = match tokio::time::timeout(Duration::from_secs(30), self.fill()).await {
                Ok(Ok(n)) => n,
                Ok(Err(e)) => return Err(MailError::new(e.to_string())),
                Err(_) => return Err(MailError::new("Le serveur d'envoi ne répond pas.")),
            };
            if n == 0 {
                return Err(MailError::new("Le serveur d'envoi ne répond pas."));
            }
        }
    }

    async fn send_line(&mut self, line: &str) -> Result<(), MailError> {
        self.stream
            .write_all(format!("{line}\r\n").as_bytes())
            .await
            .map_err(|e| MailError::new(e.to_string()))
    }

    async fn cmd(&mut self, line: &str, ok: &[u16]) -> Result<(u16, String), MailError> {
        self.send_line(line).await?;
        let (code, text) = self.reply().await?;
        if !ok.contains(&code) {
            return Err(MailError::with_code(text, code));
        }
        Ok((code, text))
    }

    async fn close(&mut self) {
        let _ = self.stream.shutdown().await;
    }
}

fn root_store() -> RootCertStore {
    let mut roots = RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    roots
}

#[allow(deprecated)] // ring keeps the build free of the aws-lc-rs C dependency; the warning is about post-quantum support.
fn tls_connector() -> TlsConnector {
    use tokio_rustls::rustls;
    let provider = rustls::crypto::ring::default_provider();
    let config = ClientConfig::builder_with_provider(Arc::new(provider))
        .with_safe_default_protocol_versions()
        .expect("default protocol versions")
        .with_root_certificates(root_store())
        .with_no_client_auth();
    TlsConnector::from(Arc::new(config))
}

async fn open(c: &Value) -> Result<Stream, MailError> {
    let host = c.get("host").and_then(Value::as_str).unwrap_or("");
    let port = c.get("port").and_then(Value::as_u64).unwrap_or(465) as u16;
    let security = c.get("security").and_then(Value::as_str).unwrap_or("ssl");
    let tcp = tokio::time::timeout(Duration::from_secs(45), TcpStream::connect((host, port)))
        .await
        .map_err(|_| MailError::new("Délai dépassé"))?
        .map_err(|e| MailError::new(e.to_string()))?;
    if security == "ssl" {
        let connector = tls_connector();
        let name = ServerName::try_from(host.to_owned())
            .map_err(|_| MailError::new("Nom de serveur invalide"))?;
        let tls = connector
            .connect(name, tcp)
            .await
            .map_err(|e| MailError::new(e.to_string()))?;
        Ok(Stream::Tls(Box::new(tls)))
    } else {
        Ok(Stream::Plain(tcp))
    }
}

async fn upgrade(session: Session, host: &str) -> Result<Session, MailError> {
    let Stream::Plain(tcp) = session.stream else {
        return Err(MailError::new("Déjà chiffré."));
    };
    let connector = tls_connector();
    let name = ServerName::try_from(host.to_owned())
        .map_err(|_| MailError::new("Nom de serveur invalide"))?;
    let tls = connector
        .connect(name, tcp)
        .await
        .map_err(|e| MailError::new(e.to_string()))?;
    Ok(Session {
        stream: Stream::Tls(Box::new(tls)),
        lines: Vec::new(),
        buf: String::new(),
    })
}

fn b64(s: &str) -> String {
    base64::engine::general_purpose::STANDARD.encode(s.as_bytes())
}

fn wrap76(s: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = s.chars().collect();
    for chunk in chars.chunks(76) {
        out.extend(chunk.iter());
        out.push_str("\r\n");
    }
    out
}

fn enc_word(s: &str) -> String {
    if s.chars().all(|c| (' '..='~').contains(&c)) {
        s.to_owned()
    } else {
        format!("=?UTF-8?B?{}?=", b64(s))
    }
}

fn addr(email: &str, name: &str) -> String {
    if name.is_empty() {
        email.to_owned()
    } else {
        format!("{} <{}>", enc_word(&name.replace('"', "")), email)
    }
}

fn html_to_text(html: &str) -> String {
    let mut t = html.to_owned();
    for (re, rep) in [
        (r"(?i)<\s*br\s*/?>", "\n"),
        (r"(?i)<\s*li[^>]*>", "\n- "),
        (r"(?i)</(p|div|h[1-6]|ul|ol|li|blockquote)>", "\n"),
    ] {
        t = Regex::new(re).unwrap().replace_all(&t, rep).into_owned();
    }
    t = Regex::new(r#"(?i)<a [^>]*href="([^"]+)"[^>]*>(.*?)</a>"#)
        .unwrap()
        .replace_all(&t, "$2 ($1)")
        .into_owned();
    t = Regex::new(r"<[^>]+>")
        .unwrap()
        .replace_all(&t, "")
        .into_owned();
    for (a, b) in [
        ("&nbsp;", " "),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&#39;", "'"),
        ("&amp;", "&"),
    ] {
        t = t.replace(a, b);
    }
    Regex::new(r"\n{3,}")
        .unwrap()
        .replace_all(&t, "\n\n")
        .trim()
        .to_owned()
}

fn build_message(c: &Value, to: &[String], cc: &[String], subject: &str, html: &str) -> String {
    let mut rnd = [0u8; 12];
    rand_bytes(&mut rnd);
    let boundary = format!("jarvis-{}", hex(&rnd));
    let from_email = c.get("fromEmail").and_then(Value::as_str).unwrap_or("");
    let from_name = c.get("fromName").and_then(Value::as_str).unwrap_or("");
    let domain = from_email
        .split('@')
        .nth(1)
        .unwrap_or("jarvis.local")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '-')
        .collect::<String>();
    let body = format!(
        "<!DOCTYPE html><html><body style=\"font-family:Segoe UI,Arial,sans-serif;font-size:15px;line-height:1.5;color:#1d1b29\">{html}</body></html>"
    );
    let mut head = vec![
        format!("From: {}", addr(from_email, from_name)),
        format!("To: {}", to.join(", ")),
    ];
    if !cc.is_empty() {
        head.push(format!("Cc: {}", cc.join(", ")));
    }
    head.push(format!("Subject: {}", enc_word(subject)));
    head.push(format!(
        "Date: {}",
        chrono::Utc::now().format("%a, %d %b %Y %H:%M:%S +0000")
    ));
    let mut id = [0u8; 16];
    rand_bytes(&mut id);
    head.push(format!("Message-ID: <{}@{}>", hex(&id), domain));
    head.push("MIME-Version: 1.0".to_owned());
    head.push(format!(
        "Content-Type: multipart/alternative; boundary=\"{boundary}\""
    ));
    format!(
        "{}\r\n\r\n--{boundary}\r\nContent-Type: text/plain; charset=UTF-8\r\nContent-Transfer-Encoding: base64\r\n\r\n{}--{boundary}\r\nContent-Type: text/html; charset=UTF-8\r\nContent-Transfer-Encoding: base64\r\n\r\n{}--{boundary}--\r\n",
        head.join("\r\n"),
        wrap76(&b64(&html_to_text(html))),
        wrap76(&b64(&body)),
    )
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// A pseudo-random run of bytes, enough for a message boundary and an id.
fn rand_bytes(out: &mut [u8]) {
    use sha2::{Digest, Sha256};
    let mut seed = format!("{}-{}", std::process::id(), now_nanos());
    let mut i = 0;
    while i < out.len() {
        let digest = Sha256::digest(seed.as_bytes());
        for b in digest.iter().take(out.len() - i) {
            out[i] = *b;
            i += 1;
        }
        seed = hex(&digest);
    }
}

fn now_nanos() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

fn friendly(e: &MailError) -> String {
    let m = &e.message;
    if Regex::new(r"(?i)certificate|self.signed")
        .unwrap()
        .is_match(m)
    {
        return "Le certificat du serveur d'envoi n'est pas reconnu. Si ton antivirus analyse les e-mails (Avast, AVG…), choisis STARTTLS avec le port 587 ; sinon vérifie l'adresse du serveur.".to_owned();
    }
    if [535, 534, 530].contains(&e.code)
        || (Regex::new(r"(?i)auth").unwrap().is_match(m) && e.code >= 500)
    {
        return "Le serveur refuse l'identifiant ou le mot de passe. Pour Gmail ou Outlook, il faut un « mot de passe d'application ».".to_owned();
    }
    if Regex::new(r"ENOTFOUND|EAI_AGAIN|dns").unwrap().is_match(m) {
        return "Serveur d'envoi introuvable : vérifie son adresse (et ta connexion).".to_owned();
    }
    if Regex::new(r"ECONNREFUSED|ETIMEDOUT|Délai|ne répond pas")
        .unwrap()
        .is_match(m)
    {
        return "Le serveur d'envoi ne répond pas sur ce port : vérifie le port et la sécurité (465 = SSL, 587 = STARTTLS).".to_owned();
    }
    if Regex::new(r"(?i)wrong version number|SSL")
        .unwrap()
        .is_match(m)
    {
        return "Mauvaise sécurité pour ce port : essaie STARTTLS avec le port 587, ou SSL avec le port 465.".to_owned();
    }
    if (500..600).contains(&e.code) {
        return format!(
            "Le serveur d'envoi refuse le message : {}",
            m.chars().take(200).collect::<String>()
        );
    }
    format!(
        "Envoi impossible : {}",
        m.chars().take(200).collect::<String>()
    )
}

fn parse_list(v: &Value) -> Vec<String> {
    match v.as_array() {
        Some(a) => a
            .iter()
            .map(|x| clean(x.as_str().unwrap_or(""), 200))
            .filter(|x| !x.is_empty())
            .collect(),
        None => Regex::new(r"[,;\s]+")
            .unwrap()
            .split(v.as_str().unwrap_or(""))
            .map(|x| clean(x, 200))
            .filter(|x| !x.is_empty())
            .collect(),
    }
}

/// Sends one e-mail; `to` and `cc` may be a string or a list.
pub async fn send(
    conf: &Value,
    password: &str,
    to: &Value,
    cc: &Value,
    subject: &str,
    html: &str,
) -> Value {
    let host = conf.get("host").and_then(Value::as_str).unwrap_or("");
    let from_email = conf.get("fromEmail").and_then(Value::as_str).unwrap_or("");
    if host.is_empty() || from_email.is_empty() {
        return json!({ "error": "Configure d'abord le serveur d'envoi dans Réglages > Services." });
    }
    let rto = parse_list(to);
    let rcc = parse_list(cc);
    if let Some(bad) = rto
        .iter()
        .chain(rcc.iter())
        .find(|x| !email_re().is_match(x))
    {
        return json!({ "error": format!("Adresse invalide : {bad}") });
    }
    if rto.is_empty() {
        return json!({ "error": "Ajoute au moins un destinataire." });
    }
    if rto.len() + rcc.len() > 50 {
        return json!({ "error": "Trop de destinataires (50 au maximum)." });
    }
    let security = conf
        .get("security")
        .and_then(Value::as_str)
        .unwrap_or("ssl");
    let user = conf.get("user").and_then(Value::as_str).unwrap_or("");

    let result = send_session(conf, password, security, user, &rto, &rcc, subject, html).await;
    match result {
        Ok(()) => json!({
            "ok": true,
            "message": format!("E-mail envoyé à {}.", rto.iter().chain(rcc.iter()).cloned().collect::<Vec<_>>().join(", ")),
        }),
        Err(e) => json!({ "error": friendly(&e) }),
    }
}

#[allow(clippy::too_many_arguments)]
async fn send_session(
    conf: &Value,
    password: &str,
    security: &str,
    user: &str,
    rto: &[String],
    rcc: &[String],
    subject: &str,
    html: &str,
) -> Result<(), MailError> {
    let host = conf
        .get("host")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let stream = open(conf).await?;
    let mut s = Session {
        stream,
        lines: Vec::new(),
        buf: String::new(),
    };
    let (code, text) = s.reply().await?;
    if code != 220 {
        return Err(MailError::with_code(text, code));
    }
    let (_, mut ehlo) = s.cmd("EHLO jarvis.local", &[250]).await?;
    if security == "starttls" {
        s.cmd("STARTTLS", &[220]).await?;
        let upgraded = upgrade(s, &host).await?;
        s = upgraded;
        let (_, text2) = s.cmd("EHLO jarvis.local", &[250]).await?;
        ehlo = text2;
    }
    if !user.is_empty() {
        if password.is_empty() {
            return Err(MailError::new(
                "Le mot de passe du serveur d'envoi manque : ajoute-le dans les réglages.",
            ));
        }
        if Regex::new(r"AUTH[ =][^\n]*PLAIN").unwrap().is_match(&ehlo) {
            s.cmd(
                &format!("AUTH PLAIN {}", b64(&format!("\0{user}\0{password}"))),
                &[235],
            )
            .await?;
        } else {
            s.cmd("AUTH LOGIN", &[334]).await?;
            s.cmd(&b64(user), &[334]).await?;
            s.cmd(&b64(password), &[235]).await?;
        }
    }
    s.cmd(
        &format!(
            "MAIL FROM:<{from_email}>",
            from_email = conf.get("fromEmail").and_then(Value::as_str).unwrap_or("")
        ),
        &[250],
    )
    .await?;
    for x in rto.iter().chain(rcc.iter()) {
        s.cmd(&format!("RCPT TO:<{x}>"), &[250, 251]).await?;
    }
    s.cmd("DATA", &[354]).await?;
    let msg = build_message(
        conf,
        rto,
        rcc,
        &{
            let s = clean(subject, 250);
            if s.is_empty() {
                "(sans objet)".to_owned()
            } else {
                s
            }
        },
        &html.chars().take(2_000_000).collect::<String>(),
    );
    let escaped = Regex::new(r"\r\n\.")
        .unwrap()
        .replace_all(&msg, "\r\n..")
        .into_owned();
    s.cmd(&format!("{escaped}\r\n."), &[250]).await?;
    s.send_line("QUIT").await.ok();
    s.close().await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_the_sending_settings() {
        assert!(clean_conf(&json!({})).is_err());
        let ok = clean_conf(&json!({
            "host": "SMTP.Gmail.com", "port": 465, "security": "ssl",
            "fromEmail": "moi@ex.fr", "fromName": "Moi"
        }))
        .unwrap();
        assert_eq!(ok["host"], "smtp.gmail.com");
        assert_eq!(ok["port"], 465);
        assert!(clean_conf(
            &json!({ "host": "smtp.gmail.com", "port": 70000, "fromEmail": "a@b.fr" })
        )
        .is_err());
        assert!(
            clean_conf(&json!({ "host": "smtp.gmail.com", "port": 587, "fromEmail": "nope" }))
                .is_err()
        );
    }

    #[test]
    fn builds_a_multipart_message() {
        let c = json!({ "fromEmail": "moi@ex.fr", "fromName": "Moi" });
        let msg = build_message(&c, &["to@ex.fr".to_owned()], &[], "Bonjour", "<p>Salut</p>");
        assert!(msg.contains("Subject: Bonjour"));
        assert!(msg.contains("To: to@ex.fr"));
        assert!(msg.contains("multipart/alternative"));
        let flat = msg.replace("\r\n", "");
        assert!(flat.contains(&b64("Salut")), "{flat}");
    }

    #[test]
    fn turns_html_into_text() {
        assert_eq!(html_to_text("<p>a</p><br><li>b</li>"), "a\n\n- b");
    }
}
