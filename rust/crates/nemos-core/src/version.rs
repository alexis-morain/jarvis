use std::sync::OnceLock;

use serde_json::Value;

static VERSION: OnceLock<String> = OnceLock::new();

/// Version is read from package.json so it never drifts from the Node server.
pub fn version() -> &'static str {
    VERSION.get_or_init(|| {
        let raw = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../package.json"
        ));
        serde_json::from_str::<Value>(raw)
            .ok()
            .and_then(|v| v.get("version").and_then(Value::as_str).map(str::to_owned))
            .unwrap_or_else(|| "0.0.0".to_owned())
    })
}
