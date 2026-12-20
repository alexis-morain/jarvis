use std::path::{Path, PathBuf};

use axum::body::{to_bytes, Body};
use axum::extract::State;
use axum::http::{header, HeaderValue, Method, Request, Response, StatusCode};
use axum::Router;
use jarvis_core::dictionary::Dictionary;
use jarvis_core::paths::JarvisPaths;
use jarvis_core::status::status;
use percent_encoding::percent_decode_str;
use serde_json::{json, Value};

const MAX_BODY: usize = 6_000_000;

pub fn router(paths: JarvisPaths) -> Router {
    Router::new().fallback(handle).with_state(paths)
}

fn empty(status: StatusCode) -> Response<Body> {
    let mut res = Response::new(Body::empty());
    *res.status_mut() = status;
    res
}

fn json_response(value: &Value) -> Response<Body> {
    let body = serde_json::to_vec(value).unwrap_or_else(|_| b"{}".to_vec());
    let mut res = Response::new(Body::from(body));
    res.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json; charset=utf-8"),
    );
    res.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    res
}

fn internal_error() -> Response<Body> {
    let mut res = json_response(&json!({ "error": "Erreur interne de Jarvis." }));
    *res.status_mut() = StatusCode::INTERNAL_SERVER_ERROR;
    res
}

fn decode_path(raw: &str) -> Result<String, ()> {
    percent_decode_str(raw)
        .decode_utf8()
        .map(|s| s.into_owned())
        .map_err(|_| ())
}

fn safe_join(base: &Path, url_path: &str) -> Option<PathBuf> {
    if url_path.contains('\0') {
        return None;
    }
    let rel = if url_path == "/" {
        "index.html"
    } else {
        url_path.trim_start_matches('/')
    };
    let mut out = base.to_path_buf();
    let mut depth = 0usize;
    for part in rel.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => {
                if depth == 0 {
                    return None;
                }
                out.pop();
                depth -= 1;
            }
            name => {
                out.push(name);
                depth += 1;
            }
        }
    }
    Some(out)
}

fn mime_for(path: &Path) -> &'static str {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    match ext {
        "html" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "webmanifest" => "application/manifest+json",
        _ => "application/octet-stream",
    }
}

async fn static_file(public_dir: &Path, raw_path: &str) -> Response<Body> {
    let Ok(decoded) = decode_path(raw_path) else {
        return internal_error();
    };
    let Some(file) = safe_join(public_dir, &decoded) else {
        return not_found();
    };
    let Ok(meta) = tokio::fs::metadata(&file).await else {
        return not_found();
    };
    if !meta.is_file() {
        return not_found();
    }
    let Ok(bytes) = tokio::fs::read(&file).await else {
        return not_found();
    };
    let mut res = Response::new(Body::from(bytes));
    res.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(mime_for(&file)),
    );
    res.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    res
}

fn not_found() -> Response<Body> {
    let mut res = Response::new(Body::from("Introuvable"));
    *res.status_mut() = StatusCode::NOT_FOUND;
    res
}

async fn handle(State(paths): State<JarvisPaths>, req: Request<Body>) -> Response<Body> {
    let port = paths.port;
    let allowed_hosts = [format!("localhost:{port}"), format!("127.0.0.1:{port}")];
    let host = req
        .headers()
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if !allowed_hosts.iter().any(|h| h == host) {
        return empty(StatusCode::FORBIDDEN);
    }
    let allowed_origins = [
        format!("http://localhost:{port}"),
        format!("http://127.0.0.1:{port}"),
    ];
    if req.method() != Method::GET {
        if let Some(origin) = req
            .headers()
            .get(header::ORIGIN)
            .and_then(|v| v.to_str().ok())
        {
            if !allowed_origins.iter().any(|o| o == origin) {
                return empty(StatusCode::FORBIDDEN);
            }
        }
    }

    let method = req.method().clone();
    let path = req.uri().path().to_owned();

    if method == Method::GET && path == "/api/status" {
        let value = serde_json::to_value(status(&paths.data_dir)).unwrap_or_else(|_| json!({}));
        return json_response(&value);
    }
    if method == Method::GET && path == "/api/dictionary" {
        let value =
            serde_json::to_value(Dictionary::read(&paths.data_dir)).unwrap_or_else(|_| json!({}));
        return json_response(&value);
    }
    if method == Method::PUT && path == "/api/dictionary" {
        let Ok(bytes) = to_bytes(req.into_body(), MAX_BODY).await else {
            return internal_error();
        };
        let raw: Value = if bytes.is_empty() {
            json!({})
        } else {
            match serde_json::from_slice(&bytes) {
                Ok(v) => v,
                Err(_) => return internal_error(),
            }
        };
        return match Dictionary::save(&paths.data_dir, &raw) {
            Ok(saved) => json_response(&serde_json::to_value(saved).unwrap_or_else(|_| json!({}))),
            Err(_) => internal_error(),
        };
    }

    if method == Method::GET {
        return static_file(&paths.public_dir, &path).await;
    }

    empty(StatusCode::METHOD_NOT_ALLOWED)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use http_body_util::BodyExt;
    use std::fs;
    use std::path::PathBuf;
    use tower::ServiceExt;

    struct Fixture {
        _dir: tempfile::TempDir,
        data: PathBuf,
        public: PathBuf,
    }

    fn fixture() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        let public = dir.path().join("public");
        fs::create_dir_all(&data).unwrap();
        fs::create_dir_all(&public).unwrap();
        fs::write(public.join("index.html"), "<html>ok</html>").unwrap();
        fs::write(public.join("app.js"), "console.log(1)").unwrap();
        fs::write(dir.path().join("secret.txt"), "secret").unwrap();
        Fixture {
            _dir: dir,
            data,
            public,
        }
    }

    fn request(method: &str, uri: &str, host: &str, body: Option<&str>) -> Request<Body> {
        let mut builder = Request::builder()
            .method(method)
            .uri(uri)
            .header(header::HOST, host);
        if body.is_some() {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
        }
        builder
            .body(
                body.map(|b| Body::from(b.to_owned()))
                    .unwrap_or_else(Body::empty),
            )
            .unwrap()
    }

    async fn send(app: Router, req: Request<Body>) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
        let res = app.oneshot(req).await.unwrap();
        let status = res.status();
        let headers = res.headers().clone();
        let bytes = res.into_body().collect().await.unwrap().to_bytes().to_vec();
        (status, headers, bytes)
    }

    fn app(f: &Fixture) -> Router {
        router(JarvisPaths::new(47821, &f.data, &f.public))
    }

    #[tokio::test]
    async fn rejects_foreign_host_and_origin() {
        let f = fixture();
        let (status, _, body) =
            send(app(&f), request("GET", "/api/status", "evil.test", None)).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert!(body.is_empty());

        let mut req = request("PUT", "/api/dictionary", "localhost:47821", Some("{}"));
        req.headers_mut()
            .insert(header::ORIGIN, HeaderValue::from_static("http://evil.test"));
        let (status, _, _) = send(app(&f), req).await;
        assert_eq!(status, StatusCode::FORBIDDEN);

        let mut req = request("PUT", "/api/dictionary", "localhost:47821", Some("{}"));
        req.headers_mut().insert(
            header::ORIGIN,
            HeaderValue::from_static("http://localhost:47821"),
        );
        let (status, _, _) = send(app(&f), req).await;
        assert_eq!(status, StatusCode::OK);

        let mut req = request("GET", "/api/status", "localhost:47821", None);
        req.headers_mut()
            .insert(header::ORIGIN, HeaderValue::from_static("http://evil.test"));
        let (status, _, _) = send(app(&f), req).await;
        assert_eq!(status, StatusCode::OK);
    }

    #[tokio::test]
    async fn status_matches_contract() {
        let f = fixture();
        fs::write(f.data.join("MES_CLES.txt"), "GEMINI_API_KEY=abc\n").unwrap();
        let (status, headers, body) = send(
            app(&f),
            request("GET", "/api/status", "127.0.0.1:47821", None),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            headers[header::CONTENT_TYPE],
            "application/json; charset=utf-8"
        );
        assert_eq!(headers[header::CACHE_CONTROL], "no-store");
        let v: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(v["hasKey"], true);
        assert_eq!(v["provider"], "gemini");
        assert_eq!(v["ready"], true);
        assert_eq!(v["version"], jarvis_core::version::version());
    }

    #[tokio::test]
    async fn dictionary_get_and_put_round_trip() {
        let f = fixture();
        let (status, _, body) = send(
            app(&f),
            request("GET", "/api/dictionary", "localhost:47821", None),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            serde_json::from_slice::<Value>(&body).unwrap(),
            json!({"words":[],"snippets":[]})
        );

        let payload = r#"{"words":[" Notion ","notion","RGPD"],"snippets":[{"trigger":"Mon  Lien","text":"x"},{"trigger":"mon lien","text":"dup"}]}"#;
        let mut req = request("PUT", "/api/dictionary", "localhost:47821", Some(payload));
        req.headers_mut().insert(
            header::ORIGIN,
            HeaderValue::from_static("http://127.0.0.1:47821"),
        );
        let (status, _, body) = send(app(&f), req).await;
        assert_eq!(status, StatusCode::OK);
        let saved: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(
            saved,
            json!({"words":["Notion","RGPD"],"snippets":[{"trigger":"Mon Lien","text":"x"}]})
        );

        let (_, _, body) = send(
            app(&f),
            request("GET", "/api/dictionary", "localhost:47821", None),
        )
        .await;
        assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), saved);
    }

    #[tokio::test]
    async fn invalid_json_is_internal_error() {
        let f = fixture();
        let (status, _, body) = send(
            app(&f),
            request("PUT", "/api/dictionary", "localhost:47821", Some("{bad")),
        )
        .await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(
            serde_json::from_slice::<Value>(&body).unwrap(),
            json!({"error": "Erreur interne de Jarvis."})
        );
    }

    #[tokio::test]
    async fn serves_static_files_and_blocks_traversal() {
        let f = fixture();
        let (status, headers, body) =
            send(app(&f), request("GET", "/", "localhost:47821", None)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, b"<html>ok</html>");
        assert_eq!(headers[header::CONTENT_TYPE], "text/html; charset=utf-8");
        assert_eq!(headers[header::CACHE_CONTROL], "no-cache");

        let (_, headers, _) =
            send(app(&f), request("GET", "/app.js", "localhost:47821", None)).await;
        assert_eq!(
            headers[header::CONTENT_TYPE],
            "text/javascript; charset=utf-8"
        );

        let (status, _, body) =
            send(app(&f), request("GET", "/missing", "localhost:47821", None)).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body, b"Introuvable");

        let (status, _, _) = send(
            app(&f),
            request("GET", "/..%2fsecret.txt", "localhost:47821", None),
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);

        let (status, _, _) = send(
            app(&f),
            request("GET", "/api/unknown", "localhost:47821", None),
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn unknown_method_is_405() {
        let f = fixture();
        let (status, _, body) = send(
            app(&f),
            request("POST", "/api/status", "localhost:47821", None),
        )
        .await;
        assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
        assert!(body.is_empty());
    }
}
