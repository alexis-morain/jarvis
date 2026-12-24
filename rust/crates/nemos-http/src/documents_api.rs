// /api/docs/<conversation>[/doc|/file|/open|/reveal|/undo|/plan]: the documents, attached files and plan
// of a Dialogue conversation (nemos_core::documents, dialogue_plan).

use std::path::Path;

use axum::body::Body;
use axum::http::{header, HeaderMap, HeaderValue, Method, Response, StatusCode};
use nemos_core::js::string;
use nemos_core::{dialogue_plan, documents, sessions};
use serde_json::{json, Value};

use super::{from_page, json_response, json_status, query_param, read_body, MAX_BODY};

fn refuse(status: StatusCode, message: &str) -> Response<Body> {
    json_status(status, &json!({ "error": message }))
}

fn missing() -> Response<Body> {
    refuse(StatusCode::NOT_FOUND, "Fichier introuvable.")
}

fn decoded(query: &str, name: &str) -> String {
    super::decode_path(&query_param(query, name)).unwrap_or_default()
}

fn download(file: &Path) -> Response<Body> {
    let Ok(bytes) = std::fs::read(file) else {
        return missing();
    };
    let name = file
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("document");
    attachment(name, bytes)
}

/// Always an attachment, in a sandbox: what the model wrote never runs as a page of Nemos.
pub(super) fn attachment(name: &str, bytes: Vec<u8>) -> Response<Body> {
    let extension = name.rsplit_once('.').map_or("", |x| x.1).to_lowercase();
    let kind = match extension.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "txt" | "md" | "csv" | "json" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    };
    // RFC 5987: the name may hold accents
    let encoded: String = name
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-._".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect();
    let mut res = Response::new(Body::from(bytes));
    let headers = res.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(kind));
    if let Ok(v) = HeaderValue::from_str(&format!("attachment; filename*=UTF-8''{encoded}")) {
        headers.insert(header::CONTENT_DISPOSITION, v);
    }
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("sandbox; default-src 'none'"),
    );
    res
}

pub(super) async fn route(
    data_dir: &Path,
    port: u16,
    method: &Method,
    path: &str,
    query: &str,
    headers: &HeaderMap,
    body: Body,
) -> Response<Body> {
    let rest = path.strip_prefix("/api/docs/").unwrap_or("");
    let (session, action) = rest.split_once('/').unwrap_or((rest, ""));
    if !sessions::valid_id(session) {
        return refuse(StatusCode::BAD_REQUEST, "Session invalide.");
    }
    let import = query_param(query, "import") == "1";
    if method == Method::GET {
        // a plain link or an <img> sends no header; the answer is an attachment no page can read
        if action == "file" {
            let name = decoded(query, "name");
            return match documents::path_of(data_dir, session, &name, import) {
                Some(f) => download(&f),
                None => missing(),
            };
        }
        if headers.get("x-nemos").and_then(|v| v.to_str().ok()) != Some("1") {
            return refuse(StatusCode::FORBIDDEN, "Refusé.");
        }
        return match action {
            "" => {
                let mut out = documents::list(data_dir, session);
                out["plan"] = dialogue_plan::read(data_dir, session).unwrap_or(Value::Null);
                json_response(&out)
            }
            "doc" => match documents::read(data_dir, session, &decoded(query, "name")) {
                Some(d) => json_response(&d),
                None => missing(),
            },
            _ => missing(),
        };
    }
    if method != Method::POST || !from_page(port, headers) {
        return refuse(StatusCode::FORBIDDEN, "Refusé.");
    }
    let Ok(b) = read_body(body, MAX_BODY).await else {
        return refuse(StatusCode::BAD_REQUEST, "Demande illisible.");
    };
    let name = string(b.get("name"));
    match action {
        "open" | "reveal" => {
            let import = b.get("import") == Some(&Value::Bool(true));
            match documents::path_of(data_dir, session, &name, import) {
                Some(f) if documents::open(&f, action == "reveal") => {
                    json_response(&json!({ "ok": true }))
                }
                Some(_) => refuse(StatusCode::BAD_REQUEST, "Impossible d'ouvrir ce fichier."),
                None => missing(),
            }
        }
        "undo" => match documents::undo(data_dir, session, &name) {
            Ok(()) => json_response(&json!({ "ok": true })),
            Err(e) => refuse(StatusCode::BAD_REQUEST, &e),
        },
        "plan" => {
            let plan = dialogue_plan::save_user(data_dir, session, &b);
            json_response(&json!({ "plan": plan }))
        }
        _ => missing(),
    }
}
