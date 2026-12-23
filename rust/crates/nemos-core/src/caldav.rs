// CalDAV (RFC 4791), read only: the calendars of a Yahoo, iCloud, Nextcloud… account, found from the
// server's address, a login and an app password. agenda.rs keeps the account and reads the iCal text.

use std::time::Duration;

use chrono::DateTime;
use reqwest::{Method, StatusCode};
use url::Url;

const TIMEOUT_SECS: u64 = 15;
const MAX_HOPS: usize = 5;
const MAX_COLLECTIONS: usize = 30;
const MAX_DEPTH: usize = 64;
const MAX_BODY: usize = 20 * 1024 * 1024;

pub const REFUSED: &str =
    "Identifiant ou mot de passe refusé. Utilise un mot de passe d'application, pas celui de ton compte.";
const NOT_CALDAV: &str = "Aucun agenda trouvé à cette adresse.";

/// Where each provider answers; the others give their own address.
pub fn server_of(kind: &str) -> Option<&'static str> {
    match kind {
        "yahoo" => Some("https://caldav.calendar.yahoo.com/"),
        "icloud" => Some("https://caldav.icloud.com/"),
        _ => None,
    }
}

#[derive(Clone, Debug)]
pub struct Account {
    pub url: String,
    pub user: String,
    pub password: String,
}

/// The iCal text of each calendar of the account, and the addresses of its owner.
#[derive(Clone, Debug, Default)]
pub struct Found {
    pub calendars: Vec<String>,
    pub me: Vec<String>,
}

// ---- XML: just enough to read a multistatus, names without their prefix ----

#[derive(Debug, Default)]
struct Node {
    name: String,
    text: String,
    children: Vec<Node>,
}

impl Node {
    fn child(&self, name: &str) -> Option<&Node> {
        self.children.iter().find(|c| c.name == name)
    }
    fn find(&self, name: &str) -> Option<&Node> {
        self.children.iter().find_map(|c| {
            if c.name == name {
                Some(c)
            } else {
                c.find(name)
            }
        })
    }
    fn href_in(&self, name: &str) -> Option<String> {
        let href = self.find(name)?.child("href")?.text.trim().to_owned();
        (!href.is_empty()).then_some(href)
    }
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let known = rest.find(';').filter(|end| *end <= 10).and_then(|end| {
            let name = &rest[1..end];
            let c = match name {
                "lt" => Some('<'),
                "gt" => Some('>'),
                "amp" => Some('&'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ => name
                    .strip_prefix("#x")
                    .and_then(|h| u32::from_str_radix(h, 16).ok())
                    .or_else(|| name.strip_prefix('#').and_then(|d| d.parse().ok()))
                    .and_then(char::from_u32),
            };
            c.map(|c| (c, end))
        });
        match known {
            Some((c, end)) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn parse_xml(xml: &str) -> Option<Node> {
    let mut stack = vec![Node::default()];
    let mut rest = xml;
    while let Some(at) = rest.find('<') {
        stack.last_mut()?.text.push_str(&unescape(&rest[..at]));
        rest = &rest[at..];
        if let Some(r) = rest.strip_prefix("<![CDATA[") {
            let end = r.find("]]>")?;
            stack.last_mut()?.text.push_str(&r[..end]);
            rest = &r[end + 3..];
            continue;
        }
        if let Some(r) = rest.strip_prefix("<!--") {
            rest = &r[r.find("-->")? + 3..];
            continue;
        }
        let end = rest.find('>')?;
        let tag = &rest[1..end];
        rest = &rest[end + 1..];
        if tag.starts_with(['?', '!']) {
            continue;
        }
        if tag.starts_with('/') {
            let done = stack.pop()?;
            stack.last_mut()?.children.push(done);
            continue;
        }
        let name = tag
            .split(|c: char| c.is_whitespace() || c == '/')
            .next()
            .unwrap_or("");
        let node = Node {
            name: name.rsplit(':').next().unwrap_or("").to_lowercase(),
            // <comp name="VEVENT"/>: the only attribute that matters
            text: if name.ends_with("comp") {
                tag.to_uppercase()
            } else {
                String::new()
            },
            children: Vec::new(),
        };
        if tag.ends_with('/') {
            stack.last_mut()?.children.push(node);
        } else {
            if stack.len() > MAX_DEPTH {
                return None;
            }
            stack.push(node);
        }
    }
    (stack.len() == 1).then(|| stack.pop()).flatten()
}

fn responses(root: &Node) -> Vec<&Node> {
    root.child("multistatus")
        .map(|m| m.children.iter().filter(|c| c.name == "response").collect())
        .unwrap_or_default()
}

// ---- requests ----

/// The password only follows a link inside the same service: iCloud answers from p12-caldav.icloud.com.
fn same_service(from: &Url, to: &Url) -> bool {
    if from.scheme() != to.scheme() {
        return false;
    }
    let (Some(a), Some(b)) = (from.host_str(), to.host_str()) else {
        return false;
    };
    let family = |f: &str| a.ends_with(f) && b.ends_with(f);
    (a == b && from.port_or_known_default() == to.port_or_known_default())
        || family(".icloud.com")
        || family(".yahoo.com")
}

struct Client<'a> {
    http: reqwest::Client,
    account: &'a Account,
}

enum Failure {
    Refused,
    NotFound,
    Other(String),
}

impl From<Failure> for String {
    fn from(f: Failure) -> String {
        match f {
            Failure::Refused => REFUSED.to_owned(),
            Failure::NotFound => NOT_CALDAV.to_owned(),
            Failure::Other(m) => m,
        }
    }
}

fn unreachable(e: &reqwest::Error) -> Failure {
    Failure::Other(
        if e.is_timeout() {
            "L'agenda ne répond pas."
        } else {
            "Impossible de joindre l'agenda."
        }
        .to_owned(),
    )
}

impl Client<'_> {
    /// Redirects are followed here: reqwest would turn a PROPFIND into a GET.
    async fn send(
        &self,
        method: &str,
        url: &Url,
        depth: &str,
        body: &str,
    ) -> Result<(Url, Node), Failure> {
        let mut at = url.clone();
        for _ in 0..MAX_HOPS {
            let method = Method::from_bytes(method.as_bytes()).map_err(|_| Failure::NotFound)?;
            let mut res = self
                .http
                .request(method, at.clone())
                .basic_auth(&self.account.user, Some(&self.account.password))
                .header("User-Agent", "Nemos")
                .header("Depth", depth)
                .header("Content-Type", "application/xml; charset=utf-8")
                .body(body.to_owned())
                .send()
                .await
                .map_err(|e| unreachable(&e))?;
            let status = res.status();
            if status.is_redirection() {
                let next = res
                    .headers()
                    .get("location")
                    .and_then(|l| l.to_str().ok())
                    .and_then(|l| at.join(l).ok())
                    .ok_or(Failure::NotFound)?;
                if !same_service(&at, &next) {
                    return Err(Failure::NotFound);
                }
                at = next;
                continue;
            }
            if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
                return Err(Failure::Refused);
            }
            if status != StatusCode::MULTI_STATUS {
                return Err(if status.is_client_error() || status.is_success() {
                    Failure::NotFound
                } else {
                    Failure::Other(format!("L'agenda a répondu {}", status.as_u16()))
                });
            }
            let mut bytes = Vec::new();
            while let Some(part) = res.chunk().await.map_err(|e| unreachable(&e))? {
                bytes.extend_from_slice(&part);
                if bytes.len() > MAX_BODY {
                    return Err(Failure::Other("Cet agenda est trop volumineux.".to_owned()));
                }
            }
            let node = parse_xml(&String::from_utf8_lossy(&bytes)).ok_or(Failure::NotFound)?;
            return Ok((at, node));
        }
        Err(Failure::NotFound)
    }

    fn link(from: &Url, href: &str) -> Result<Url, Failure> {
        from.join(href)
            .ok()
            .filter(|to| same_service(from, to))
            .ok_or(Failure::NotFound)
    }

    /// The account's own page on the server: at the address given, else where RFC 6764 says to look.
    async fn principal(&self) -> Result<Url, Failure> {
        const ASK: &str = r#"<?xml version="1.0" encoding="utf-8"?><d:propfind xmlns:d="DAV:"><d:prop><d:current-user-principal/></d:prop></d:propfind>"#;
        let base = Url::parse(&self.account.url).map_err(|_| Failure::NotFound)?;
        let mut last = Failure::NotFound;
        for path in ["", "/.well-known/caldav", "/remote.php/dav/"] {
            let url = base.join(path).map_err(|_| Failure::NotFound)?;
            match self.send("PROPFIND", &url, "0", ASK).await {
                Ok((at, xml)) => {
                    if let Some(href) = xml.href_in("current-user-principal") {
                        return Self::link(&at, &href);
                    }
                }
                // no other address will take this password
                Err(Failure::Refused) => return Err(Failure::Refused),
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    async fn collections(&self) -> Result<(Vec<Url>, Vec<String>), Failure> {
        const HOME: &str = r#"<?xml version="1.0" encoding="utf-8"?><d:propfind xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav"><d:prop><c:calendar-home-set/><c:calendar-user-address-set/></d:prop></d:propfind>"#;
        const LIST: &str = r#"<?xml version="1.0" encoding="utf-8"?><d:propfind xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav"><d:prop><d:resourcetype/><c:supported-calendar-component-set/></d:prop></d:propfind>"#;
        let principal = self.principal().await?;
        let (at, xml) = self.send("PROPFIND", &principal, "0", HOME).await?;
        let me = xml
            .find("calendar-user-address-set")
            .map(|set| {
                set.children
                    .iter()
                    .filter_map(|h| h.text.trim().strip_prefix("mailto:"))
                    .map(str::to_lowercase)
                    .collect()
            })
            .unwrap_or_default();
        let home = xml.href_in("calendar-home-set").ok_or(Failure::NotFound)?;
        let home = Self::link(&at, &home)?;
        let (at, xml) = self.send("PROPFIND", &home, "1", LIST).await?;
        let urls = responses(&xml)
            .into_iter()
            .filter(|r| {
                let calendar = r
                    .find("resourcetype")
                    .is_some_and(|t| t.child("calendar").is_some());
                // task lists are collections of the same kind, without VEVENT
                let events = r
                    .find("supported-calendar-component-set")
                    .filter(|s| !s.children.is_empty())
                    .map_or(true, |s| {
                        s.children.iter().any(|c| c.text.contains("VEVENT"))
                    });
                calendar && events
            })
            .filter_map(|r| Self::link(&at, r.child("href")?.text.trim()).ok())
            .take(MAX_COLLECTIONS)
            .collect();
        Ok((urls, me))
    }

    async fn events(&self, url: &Url, from_ms: i64, to_ms: i64) -> Result<String, Failure> {
        let utc = |ms: i64| {
            DateTime::from_timestamp_millis(ms)
                .map(|d| d.format("%Y%m%dT%H%M%SZ").to_string())
                .unwrap_or_default()
        };
        let ask = format!(
            r#"<?xml version="1.0" encoding="utf-8"?><c:calendar-query xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav"><d:prop><c:calendar-data/></d:prop><c:filter><c:comp-filter name="VCALENDAR"><c:comp-filter name="VEVENT"><c:time-range start="{}" end="{}"/></c:comp-filter></c:comp-filter></c:filter></c:calendar-query>"#,
            utc(from_ms),
            utc(to_ms)
        );
        let (_, xml) = self.send("REPORT", url, "1", &ask).await?;
        Ok(responses(&xml)
            .into_iter()
            .filter_map(|r| r.find("calendar-data"))
            .map(|d| d.text.trim().to_owned())
            .collect::<Vec<_>>()
            .join("\r\n"))
    }
}

/// Reads every calendar of the account between two dates. One unreadable calendar does not hide the others.
pub async fn read(account: &Account, from_ms: i64, to_ms: i64) -> Result<Found, String> {
    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(TIMEOUT_SECS))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| String::from(unreachable(&e)))?;
    let client = Client { http, account };
    let (urls, mut me) = client.collections().await?;
    if urls.is_empty() {
        return Err(NOT_CALDAV.to_owned());
    }
    if account.user.contains('@') {
        me.push(account.user.to_lowercase());
    }
    let mut calendars = Vec::new();
    let mut failed = None;
    for url in &urls {
        match client.events(url, from_ms, to_ms).await {
            Ok(text) => calendars.push(text),
            Err(e) => failed = Some(e),
        }
    }
    match failed {
        Some(e) if calendars.is_empty() => Err(e.into()),
        _ => Ok(Found { calendars, me }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[test]
    fn reads_the_xml_of_any_prefix() {
        let xml = r#"<?xml version="1.0"?><!-- a --><D:multistatus xmlns:D="DAV:"><D:response><D:href>/a%20b/</D:href>
            <D:propstat><D:prop><x:calendar-data xmlns:x="y">SUMMARY:A &amp; B&#13;&#xE9;</x:calendar-data></D:prop></D:propstat></D:response>
            <D:response><D:href>/c/</D:href><calendar-data><![CDATA[L<1>]]></calendar-data></D:response></D:multistatus>"#;
        let root = parse_xml(xml).unwrap();
        let r = responses(&root);
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].child("href").unwrap().text, "/a%20b/");
        assert_eq!(r[0].find("calendar-data").unwrap().text, "SUMMARY:A & B\ré");
        assert_eq!(r[1].find("calendar-data").unwrap().text, "L<1>");
        assert!(parse_xml("<a><b></a>").is_none());
        assert!(parse_xml(&"<a>".repeat(500)).is_none());
    }

    #[test]
    fn the_password_stays_in_the_service() {
        let u = |s: &str| Url::parse(s).unwrap();
        let ok = |a: &str, b: &str| same_service(&u(a), &u(b));
        assert!(ok(
            "https://caldav.icloud.com/",
            "https://p12-caldav.icloud.com/1/"
        ));
        assert!(ok(
            "https://cloud.test/",
            "https://cloud.test/remote.php/dav/"
        ));
        assert!(!ok("https://cloud.test/", "https://autre.test/"));
        assert!(!ok("https://cloud.test/", "http://cloud.test/"));
        assert!(!ok(
            "https://caldav.icloud.com/",
            "https://icloud.com.pirate.test/"
        ));
    }

    /// A small Nextcloud: redirect, principal, home, an event calendar and a task list.
    async fn server() -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/", listener.local_addr().unwrap());
        tokio::spawn(async move {
            while let Ok((mut s, _)) = listener.accept().await {
                tokio::spawn(async move {
                    let mut req = Vec::new();
                    let mut buf = [0u8; 4096];
                    loop {
                        let n = s.read(&mut buf).await.unwrap_or(0);
                        req.extend_from_slice(&buf[..n]);
                        let text = String::from_utf8_lossy(&req).into_owned();
                        let done = text.split_once("\r\n\r\n").is_some_and(|(head, body)| {
                            let len = head
                                .lines()
                                .find_map(|l| {
                                    l.to_lowercase()
                                        .strip_prefix("content-length:")
                                        .and_then(|v| v.trim().parse::<usize>().ok())
                                })
                                .unwrap_or(0);
                            body.len() >= len
                        });
                        if n == 0 || done {
                            break;
                        }
                    }
                    let text = String::from_utf8_lossy(&req).into_owned();
                    let line = text.lines().next().unwrap_or("").to_owned();
                    let multi = |body: &str| {
                        (
                            "207 Multi-Status",
                            String::new(),
                            format!(
                                r#"<d:multistatus xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav">{body}</d:multistatus>"#
                            ),
                        )
                    };
                    // "lea:bon" in base64
                    let (status, extra, body) = if !text.contains("Basic bGVhOmJvbg==") {
                        ("401 Unauthorized", String::new(), String::new())
                    } else if line.starts_with("PROPFIND /.well-known/caldav ") {
                        (
                            "301 Moved Permanently",
                            "Location: /dav/\r\n".to_owned(),
                            String::new(),
                        )
                    } else if line.starts_with("PROPFIND /dav/ ") {
                        multi("<d:response><d:href>/dav/</d:href><d:current-user-principal><d:href>/dav/lea/</d:href></d:current-user-principal></d:response>")
                    } else if line.starts_with("PROPFIND /dav/lea/ ") {
                        multi("<d:response><c:calendar-home-set><d:href>/dav/cal/</d:href></c:calendar-home-set><c:calendar-user-address-set><d:href>mailto:Lea@exemple.fr</d:href></c:calendar-user-address-set></d:response>")
                    } else if line.starts_with("PROPFIND /dav/cal/ ") {
                        multi(
                            r#"<d:response><d:href>/dav/cal/</d:href><d:resourcetype><d:collection/></d:resourcetype></d:response>
                            <d:response><d:href>/dav/cal/perso/</d:href><d:resourcetype><d:collection/><c:calendar/></d:resourcetype><c:supported-calendar-component-set><c:comp name="VEVENT"/></c:supported-calendar-component-set></d:response>
                            <d:response><d:href>/dav/cal/taches/</d:href><d:resourcetype><c:calendar/></d:resourcetype><c:supported-calendar-component-set><c:comp name="VTODO"/></c:supported-calendar-component-set></d:response>"#,
                        )
                    } else if line.starts_with("REPORT /dav/cal/perso/ ")
                        && text.contains("19700101T000000Z")
                    {
                        multi("<d:response><c:calendar-data>BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nSUMMARY:Point &amp; café\r\nEND:VEVENT\r\nEND:VCALENDAR</c:calendar-data></d:response>")
                    } else {
                        ("404 Not Found", String::new(), String::new())
                    };
                    let _ = s
                        .write_all(format!("HTTP/1.1 {status}\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes())
                        .await;
                });
            }
        });
        base
    }

    #[tokio::test]
    async fn finds_the_calendars_from_the_address_of_the_server() {
        let mut account = Account {
            url: server().await,
            user: "lea".to_owned(),
            password: "bon".to_owned(),
        };
        let found = read(&account, 0, 86_400_000).await.unwrap();
        assert_eq!(found.calendars.len(), 1);
        assert!(found.calendars[0].contains("SUMMARY:Point & café"));
        assert_eq!(found.me, ["lea@exemple.fr"]);

        account.password = "faux".to_owned();
        assert_eq!(read(&account, 0, 1).await.unwrap_err(), REFUSED);
    }
}
