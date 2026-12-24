// /api/charte and /api/artefacts[/<id>[/file|/app|/delete|/remix], /pin, /import]: the home's design charter and
// pinned artefacts (nemos_core::artefacts).

use std::path::Path;

use axum::body::Body;
use axum::http::{HeaderMap, Method, Response, StatusCode};
use nemos_core::artefacts;
use nemos_core::js::string;
use serde_json::{json, Value};

use super::documents_api::attachment;
use super::{from_page, json_response, json_status, read_body, MAX_BODY};

fn refuse(status: StatusCode, message: &str) -> Response<Body> {
    json_status(status, &json!({ "error": message }))
}

fn missing() -> Response<Body> {
    refuse(StatusCode::NOT_FOUND, "Artefact introuvable.")
}

fn answer(result: Result<Value, String>) -> Response<Body> {
    match result {
        Ok(v) => json_response(&v),
        Err(e) => refuse(StatusCode::BAD_REQUEST, &e),
    }
}

pub(super) async fn route(
    data_dir: &Path,
    port: u16,
    method: &Method,
    path: &str,
    headers: &HeaderMap,
    body: Body,
) -> Response<Body> {
    let rest = path.strip_prefix("/api/artefacts").unwrap_or("");
    let rest = rest.strip_prefix('/').unwrap_or(rest);
    let (id, action) = rest.split_once('/').unwrap_or((rest, ""));
    if method == Method::GET {
        // a plain link sends no header; the answer is an attachment no page can read
        if action == "file" {
            return match artefacts::file(data_dir, id) {
                Some((name, bytes)) => attachment(&name, bytes),
                None => missing(),
            };
        }
        if headers.get("x-nemos").and_then(|v| v.to_str().ok()) != Some("1") {
            return refuse(StatusCode::FORBIDDEN, "Refusé.");
        }
        return match (path, id, action) {
            ("/api/charte", _, _) => json_response(&artefacts::charter(data_dir)),
            (_, "", "") => json_response(&artefacts::list(data_dir)),
            (_, id, "") => match artefacts::read(data_dir, id) {
                Some(a) => json_response(&a),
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
    let ok = |()| json!({ "ok": true });
    let made = |id: String| json!({ "id": id });
    answer(match (path, id, action) {
        ("/api/charte", _, _) => artefacts::save_charter(data_dir, &b),
        (_, "pin", "") => {
            artefacts::pin(data_dir, &string(b.get("session")), &string(b.get("name"))).map(made)
        }
        (_, "import", "") => {
            artefacts::import(data_dir, &string(b.get("name")), &string(b.get("content"))).map(made)
        }
        (_, id, "app") => {
            artefacts::set_app(data_dir, id, b.get("app") == Some(&Value::Bool(true))).map(ok)
        }
        (_, id, "delete") => artefacts::remove(data_dir, id).map(ok),
        (_, id, "remix") => artefacts::remix(data_dir, id, &string(b.get("session")))
            .map(|name| json!({ "name": name })),
        _ => return missing(),
    })
}
