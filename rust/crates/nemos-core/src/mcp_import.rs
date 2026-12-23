// "Récupérer depuis…": finds the MCP servers already set up in other apps on this computer and turns
// them into Nemos's shape. Read only: nothing is ever written to these files.
//  - Claude Desktop: claude_desktop_config.json (mcpServers)
//  - Claude Code: ~/.claude.json (mcpServers, and projects.<path>.mcpServers) and the .mcp.json of
//    those projects
//  - ChatGPT desktop: shares the Codex configuration, ~/.codex/config.toml ([mcp_servers.<name>])
//  - Mistral Vibe: ~/.vibe/config.toml ([[mcp_servers]]), or $VIBE_HOME/config.toml
// Port of mcp-import.js.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use regex::Regex;
use serde_json::{json, Map, Value};

pub const SOURCES: &[(&str, &str)] = &[
    ("claude-desktop", "Claude Desktop"),
    ("claude-code", "Claude Code"),
    ("chatgpt", "ChatGPT (Codex)"),
    ("vibe", "Mistral Vibe"),
];

// ---- a small TOML reader: the subset these config files use ----

struct Toml<'a> {
    s: &'a [char],
    i: usize,
}

impl Toml<'_> {
    fn ws(&mut self) {
        while self.i < self.s.len() && (self.s[self.i] == ' ' || self.s[self.i] == '\t') {
            self.i += 1;
        }
    }

    fn wsnl(&mut self) {
        loop {
            self.ws();
            if self.i < self.s.len() && self.s[self.i] == '#' {
                while self.i < self.s.len() && self.s[self.i] != '\n' {
                    self.i += 1;
                }
            }
            if self.i < self.s.len() && self.s[self.i] == '\n' {
                self.i += 1;
                continue;
            }
            break;
        }
    }

    fn starts_with(&self, pat: &str) -> bool {
        let p: Vec<char> = pat.chars().collect();
        self.i + p.len() <= self.s.len() && self.s[self.i..self.i + p.len()] == p[..]
    }

    fn err(&self, m: &str) -> String {
        format!("TOML: {m} (position {})", self.i)
    }

    fn esc(&mut self) -> Result<String, String> {
        let c = self.s[self.i];
        self.i += 1;
        match c {
            'b' => Ok("\u{8}".to_owned()),
            't' => Ok("\t".to_owned()),
            'n' => Ok("\n".to_owned()),
            'f' => Ok("\u{c}".to_owned()),
            'r' => Ok("\r".to_owned()),
            '"' => Ok("\"".to_owned()),
            '\\' => Ok("\\".to_owned()),
            'u' | 'U' => {
                let n = if c == 'u' { 4 } else { 8 };
                if self.i + n > self.s.len() {
                    return Err(self.err("échappement inconnu"));
                }
                let h: String = self.s[self.i..self.i + n].iter().collect();
                self.i += n;
                let code =
                    u32::from_str_radix(&h, 16).map_err(|_| self.err("échappement inconnu"))?;
                Ok(char::from_u32(code)
                    .map(|c| c.to_string())
                    .unwrap_or_default())
            }
            _ => Err(self.err("échappement inconnu")),
        }
    }

    fn string(&mut self) -> Result<String, String> {
        if self.starts_with("\"\"\"") {
            self.i += 3;
            if self.i < self.s.len() && self.s[self.i] == '\n' {
                self.i += 1;
            }
            let mut out = String::new();
            while self.i < self.s.len() && !self.starts_with("\"\"\"") {
                if self.s[self.i] == '\\' {
                    self.i += 1;
                    if self.i < self.s.len() && (self.s[self.i] == '\n' || self.s[self.i] == ' ') {
                        while self.i < self.s.len() && self.s[self.i].is_whitespace() {
                            self.i += 1;
                        }
                        continue;
                    }
                    out += &self.esc()?;
                } else {
                    out.push(self.s[self.i]);
                    self.i += 1;
                }
            }
            self.i += 3;
            return Ok(out);
        }
        if self.starts_with("'''") {
            self.i += 3;
            if self.i < self.s.len() && self.s[self.i] == '\n' {
                self.i += 1;
            }
            let rest: String = self.s[self.i..].iter().collect();
            let Some(end) = rest.find("'''") else {
                return Err(self.err("chaîne non fermée"));
            };
            let out: String = rest[..end].to_owned();
            self.i += end + 3;
            return Ok(out);
        }
        if self.s[self.i] == '\'' {
            let rest: String = self.s[self.i + 1..].iter().collect();
            let Some(end) = rest.find('\'') else {
                return Err(self.err("chaîne non fermée"));
            };
            let out: String = rest[..end].to_owned();
            self.i += end + 2;
            return Ok(out);
        }
        self.i += 1;
        let mut out = String::new();
        while self.i < self.s.len() && self.s[self.i] != '"' {
            if self.s[self.i] == '\n' {
                return Err(self.err("chaîne non fermée"));
            }
            if self.s[self.i] == '\\' {
                self.i += 1;
                out += &self.esc()?;
            } else {
                out.push(self.s[self.i]);
                self.i += 1;
            }
        }
        if self.i >= self.s.len() {
            return Err(self.err("chaîne non fermée"));
        }
        self.i += 1;
        Ok(out)
    }

    fn key(&mut self) -> Result<String, String> {
        self.ws();
        if self.i < self.s.len() && (self.s[self.i] == '"' || self.s[self.i] == '\'') {
            return self.string();
        }
        let rest: String = self.s[self.i..].iter().collect();
        let re = Regex::new(r"^[A-Za-z0-9_-]+").unwrap();
        match re.find(&rest) {
            Some(m) => {
                self.i += m.as_str().chars().count();
                Ok(m.as_str().to_owned())
            }
            None => Err(self.err("clé attendue")),
        }
    }

    fn key_path(&mut self) -> Result<Vec<String>, String> {
        let mut ks = vec![self.key()?];
        self.ws();
        while self.i < self.s.len() && self.s[self.i] == '.' {
            self.i += 1;
            ks.push(self.key()?);
            self.ws();
        }
        Ok(ks)
    }

    fn value(&mut self) -> Result<Value, String> {
        self.ws();
        if self.i >= self.s.len() {
            return Err(self.err("valeur attendue"));
        }
        let c = self.s[self.i];
        if c == '"' || c == '\'' {
            return Ok(Value::String(self.string()?));
        }
        if c == '[' {
            self.i += 1;
            let mut arr = Vec::new();
            loop {
                self.wsnl();
                if self.i < self.s.len() && self.s[self.i] == ']' {
                    self.i += 1;
                    return Ok(Value::Array(arr));
                }
                arr.push(self.value()?);
                self.wsnl();
                if self.i < self.s.len() && self.s[self.i] == ',' {
                    self.i += 1;
                    continue;
                }
                self.wsnl();
                if self.i < self.s.len() && self.s[self.i] == ']' {
                    self.i += 1;
                    return Ok(Value::Array(arr));
                }
                return Err(self.err("tableau mal formé"));
            }
        }
        if c == '{' {
            self.i += 1;
            let mut obj = Map::new();
            self.ws();
            if self.i < self.s.len() && self.s[self.i] == '}' {
                self.i += 1;
                return Ok(Value::Object(obj));
            }
            loop {
                let ks = self.key_path()?;
                if self.i >= self.s.len() || self.s[self.i] != '=' {
                    return Err(self.err("= attendu"));
                }
                self.i += 1;
                let v = self.value()?;
                set_path(&mut obj, &ks, v)?;
                self.ws();
                if self.i < self.s.len() && self.s[self.i] == ',' {
                    self.i += 1;
                    continue;
                }
                if self.i < self.s.len() && self.s[self.i] == '}' {
                    self.i += 1;
                    return Ok(Value::Object(obj));
                }
                return Err(self.err("table en ligne mal formée"));
            }
        }
        let rest: String = self.s[self.i..].iter().collect();
        let re = Regex::new(r"^[^\s,\]}#]+").unwrap();
        let Some(m) = re.find(&rest) else {
            return Err(self.err("valeur attendue"));
        };
        let v = m.as_str().to_owned();
        self.i += v.chars().count();
        if v == "true" {
            return Ok(Value::Bool(true));
        }
        if v == "false" {
            return Ok(Value::Bool(false));
        }
        if Regex::new(r"^[+-]?(\d[\d_]*)(\.\d+)?([eE][+-]?\d+)?$")
            .unwrap()
            .is_match(&v)
        {
            let cleaned = v.replace('_', "");
            return Ok(cleaned
                .parse::<i64>()
                .map(|n| json!(n))
                .or_else(|_| cleaned.parse::<f64>().map(|f| json!(f)))
                .unwrap_or(Value::String(cleaned)));
        }
        Ok(Value::String(v))
    }
}

fn set_path(obj: &mut Map<String, Value>, ks: &[String], v: Value) -> Result<(), String> {
    if ks.is_empty() {
        return Ok(());
    }
    let mut current = obj;
    for k in &ks[..ks.len() - 1] {
        let entry = current
            .entry(k.clone())
            .or_insert_with(|| Value::Object(Map::new()));
        if !entry.is_object() {
            return Err("TOML: clé en double".to_owned());
        }
        current = entry.as_object_mut().unwrap();
    }
    current.insert(ks[ks.len() - 1].clone(), v);
    Ok(())
}

/// Parses the subset of TOML these config files use.
pub fn parse_toml(src: &str) -> Result<Value, String> {
    let cleaned = src
        .strip_prefix('\u{feff}')
        .unwrap_or(src)
        .replace("\r\n", "\n");
    let chars: Vec<char> = cleaned.chars().collect();
    let mut t = Toml { s: &chars, i: 0 };
    let mut root = Map::new();
    // The current table is addressed by its key path so nested tables share the tree.
    let mut cur: Vec<String> = Vec::new();
    loop {
        t.wsnl();
        if t.i >= t.s.len() {
            break;
        }
        if t.s[t.i] == '[' {
            let arr = t.i + 1 < t.s.len() && t.s[t.i + 1] == '[';
            t.i += if arr { 2 } else { 1 };
            let ks = t.key_path()?;
            if t.i >= t.s.len() || t.s[t.i] != ']' {
                return Err(t.err("] attendu"));
            }
            t.i += if arr { 2 } else { 1 };
            // move/create the table
            let mut node = &mut root;
            for (n, k) in ks.iter().enumerate() {
                let last = n == ks.len() - 1;
                if last && arr {
                    let e = node
                        .entry(k.clone())
                        .or_insert_with(|| Value::Array(Vec::new()));
                    if !e.is_array() {
                        *e = Value::Array(Vec::new());
                    }
                    e.as_array_mut().unwrap().push(Value::Object(Map::new()));
                    break;
                }
                let e = node
                    .entry(k.clone())
                    .or_insert_with(|| Value::Object(Map::new()));
                if e.is_array() {
                    node = e
                        .as_array_mut()
                        .unwrap()
                        .last_mut()
                        .unwrap()
                        .as_object_mut()
                        .unwrap();
                } else {
                    node = e.as_object_mut().unwrap();
                }
            }
            cur = ks;
            continue;
        }
        let ks = t.key_path()?;
        if t.i >= t.s.len() || t.s[t.i] != '=' {
            return Err(t.err("= attendu"));
        }
        t.i += 1;
        let v = t.value()?;
        // set inside the current table
        let mut node = &mut root;
        for k in &cur {
            let e = node
                .entry(k.clone())
                .or_insert_with(|| Value::Object(Map::new()));
            node = if e.is_array() {
                e.as_array_mut()
                    .unwrap()
                    .last_mut()
                    .unwrap()
                    .as_object_mut()
                    .unwrap()
            } else {
                e.as_object_mut().unwrap()
            };
        }
        set_path(node, &ks, v)?;
        t.ws();
        if t.i < t.s.len() && t.s[t.i] == '#' {
            while t.i < t.s.len() && t.s[t.i] != '\n' {
                t.i += 1;
            }
        }
        if t.i < t.s.len() && t.s[t.i] != '\n' {
            return Err(t.err("fin de ligne attendue"));
        }
    }
    Ok(Value::Object(root))
}

// ---- turning one entry into Nemos's shape ----

/// `${VAR}` and `${VAR:-default}`: the value from this computer's environment, "" when unknown.
fn expand(v: &Value) -> String {
    let s = match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    };
    let re = Regex::new(r"\$\{([A-Za-z_][A-Za-z0-9_]*)(?::-([^}]*))?\}").unwrap();
    re.replace_all(&s, |c: &regex::Captures| {
        let name = c.get(1).map(|m| m.as_str()).unwrap_or("");
        std::env::var(name)
            .ok()
            .or_else(|| c.get(2).map(|m| m.as_str().to_owned()))
            .unwrap_or_default()
    })
    .into_owned()
}

fn str_map(o: Option<&Value>) -> Map<String, Value> {
    let mut out = Map::new();
    if let Some(o) = o.and_then(Value::as_object) {
        for (k, v) in o {
            if matches!(v, Value::String(_) | Value::Number(_) | Value::Bool(_)) {
                out.insert(k.clone(), Value::String(expand(v)));
            }
        }
    }
    out
}

fn str_list(a: Option<&Value>) -> Vec<Value> {
    a.and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter(|x| matches!(x, Value::String(_) | Value::Number(_)))
                .map(|x| Value::String(expand(x)))
                .collect()
        })
        .unwrap_or_default()
}

pub(crate) fn from_json_entry(name: &str, e: &Value) -> Value {
    let Some(o) = e.as_object() else {
        return Value::Null;
    };
    let type_ = o
        .get("type")
        .or_else(|| o.get("transport"))
        .and_then(Value::as_str)
        .map(str::to_owned)
        .unwrap_or_else(|| {
            if o.get("url").and_then(Value::as_str).is_some() {
                "http".to_owned()
            } else {
                "stdio".to_owned()
            }
        })
        .to_lowercase();
    if type_ == "stdio" {
        let Some(cmd) = o.get("command").and_then(Value::as_str) else {
            return Value::Null;
        };
        return json!({
            "name": name,
            "transport": "stdio",
            "command": expand(&Value::String(cmd.to_owned())),
            "args": str_list(o.get("args")),
            "env": Value::Object(str_map(o.get("env"))),
        });
    }
    if type_ == "http" || type_ == "streamable-http" || type_ == "streamablehttp" {
        let Some(url) = o.get("url").and_then(Value::as_str) else {
            return Value::Null;
        };
        return json!({
            "name": name,
            "transport": "http",
            "url": expand(&Value::String(url.to_owned())),
            "headers": Value::Object(str_map(o.get("headers"))),
        });
    }
    json!({ "name": name, "unsupported": type_ })
}

fn from_codex_entry(name: &str, e: &Value) -> Value {
    let Some(o) = e.as_object() else {
        return Value::Null;
    };
    let mut env = str_map(o.get("env"));
    if let Some(list) = o.get("env_vars").and_then(Value::as_array) {
        for v in list {
            let n = v
                .as_str()
                .map(str::to_owned)
                .or_else(|| v.get("name").and_then(Value::as_str).map(str::to_owned));
            if let Some(n) = n {
                if let Ok(val) = std::env::var(&n) {
                    env.insert(n, Value::String(val));
                }
            }
        }
    }
    let disabled = o.get("enabled") == Some(&Value::Bool(false));
    if let Some(cmd) = o.get("command").and_then(Value::as_str) {
        return json!({
            "name": name,
            "disabled": disabled,
            "transport": "stdio",
            "command": cmd,
            "args": str_list(o.get("args")),
            "env": Value::Object(env),
        });
    }
    if let Some(url) = o.get("url").and_then(Value::as_str) {
        let mut headers = str_map(o.get("http_headers"));
        if let Some(eh) = o.get("env_http_headers").and_then(Value::as_object) {
            for (h, n) in eh {
                if let Some(name) = n.as_str() {
                    if let Ok(val) = std::env::var(name) {
                        if !val.is_empty() {
                            headers.insert(h.clone(), Value::String(val));
                        }
                    }
                }
            }
        }
        if let Some(bt) = o.get("bearer_token_env_var").and_then(Value::as_str) {
            if let Ok(val) = std::env::var(bt) {
                headers.insert(
                    "Authorization".into(),
                    Value::String(format!("Bearer {val}")),
                );
            }
        }
        return json!({
            "name": name,
            "disabled": disabled,
            "transport": "http",
            "url": url,
            "headers": Value::Object(headers),
        });
    }
    Value::Null
}

fn from_vibe_entry(e: &Value) -> Value {
    let Some(o) = e.as_object() else {
        return Value::Null;
    };
    let Some(name) = o.get("name").and_then(Value::as_str) else {
        return Value::Null;
    };
    let type_ = o
        .get("transport")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .unwrap_or_else(|| {
            if o.get("url").and_then(Value::as_str).is_some() {
                "http".to_owned()
            } else {
                "stdio".to_owned()
            }
        })
        .to_lowercase();
    if type_ == "stdio" {
        let Some(cmd) = o.get("command").and_then(Value::as_str) else {
            return Value::Null;
        };
        return json!({
            "name": name,
            "transport": "stdio",
            "command": cmd,
            "args": str_list(o.get("args")),
            "env": Value::Object(str_map(o.get("env"))),
        });
    }
    let Some(url) = o.get("url").and_then(Value::as_str) else {
        return Value::Null;
    };
    let auth = o
        .get("auth")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    if auth.get("type").and_then(Value::as_str) == Some("oauth") {
        return json!({ "name": name, "unsupported": "oauth" });
    }
    let mut headers = str_map(o.get("headers"));
    for (k, v) in str_map(Some(&Value::Object(auth.clone()))) {
        let _ = k;
        let _ = v;
    }
    if let Some(auth_headers) = auth.get("headers") {
        for (k, v) in str_map(Some(auth_headers)) {
            headers.insert(k, v);
        }
    }
    let key_env = o
        .get("api_key_env")
        .and_then(Value::as_str)
        .or_else(|| auth.get("api_key_env").and_then(Value::as_str));
    if let Some(key_env) = key_env {
        if let Ok(val) = std::env::var(key_env) {
            let header = o
                .get("api_key_header")
                .and_then(Value::as_str)
                .or_else(|| auth.get("api_key_header").and_then(Value::as_str))
                .unwrap_or("Authorization");
            let format = o
                .get("api_key_format")
                .and_then(Value::as_str)
                .or_else(|| auth.get("api_key_format").and_then(Value::as_str))
                .unwrap_or("Bearer {token}");
            headers.insert(
                header.to_owned(),
                Value::String(format.replace("{token}", &val)),
            );
        }
    }
    json!({ "name": name, "transport": "http", "url": url, "headers": Value::Object(headers) })
}

// ---- where each app keeps its file, for this system ----

/// The files to read for each app, on this system.
pub fn locations() -> HashMap<&'static str, Vec<PathBuf>> {
    let home = home();
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let app_data = env("APPDATA").unwrap_or_else(|| home.join("AppData").join("Roaming"));
    let mut claude_desktop = Vec::new();
    if cfg!(windows) {
        claude_desktop.push(app_data.join("Claude").join("claude_desktop_config.json"));
        let pk = env("LOCALAPPDATA")
            .unwrap_or_else(|| home.join("AppData").join("Local"))
            .join("Packages");
        if let Ok(entries) = std::fs::read_dir(&pk) {
            for d in entries.flatten() {
                let name = d.file_name().to_string_lossy().into_owned();
                if name.to_lowercase().starts_with("claude_") {
                    claude_desktop.push(
                        d.path()
                            .join("LocalCache")
                            .join("Roaming")
                            .join("Claude")
                            .join("claude_desktop_config.json"),
                    );
                }
            }
        }
    } else if cfg!(target_os = "macos") {
        claude_desktop.push(
            home.join("Library")
                .join("Application Support")
                .join("Claude")
                .join("claude_desktop_config.json"),
        );
    } else {
        claude_desktop.push(
            env("XDG_CONFIG_HOME")
                .unwrap_or_else(|| home.join(".config"))
                .join("Claude")
                .join("claude_desktop_config.json"),
        );
    }
    let mut out = HashMap::new();
    out.insert("claude-desktop", claude_desktop);
    out.insert(
        "claude-code",
        vec![env("CLAUDE_CONFIG_DIR")
            .unwrap_or_else(|| home.clone())
            .join(".claude.json")],
    );
    out.insert(
        "chatgpt",
        vec![env("CODEX_HOME")
            .unwrap_or_else(|| home.join(".codex"))
            .join("config.toml")],
    );
    out.insert(
        "vibe",
        vec![env("VIBE_HOME")
            .unwrap_or_else(|| home.join(".vibe"))
            .join("config.toml")],
    );
    out
}

fn home() -> PathBuf {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .unwrap_or_default()
}

fn read_text(f: &Path) -> Option<String> {
    let st = std::fs::metadata(f).ok()?;
    if !st.is_file() || st.len() > 5_000_000 {
        return None;
    }
    std::fs::read_to_string(f).ok()
}

/// Every app with what was found: `{ id, label, files, servers, error? }`.
pub fn scan() -> Vec<Value> {
    let loc = locations();
    let mut out = Vec::new();
    for (id, label) in SOURCES {
        let mut src_files: Vec<Value> = Vec::new();
        let mut servers: Vec<Value> = Vec::new();
        let mut error = String::new();
        let files = loc.get(id).cloned().unwrap_or_default();
        for f in &files {
            let Some(text) = read_text(f) else {
                continue;
            };
            src_files.push(json!(f.to_string_lossy()));
            let mut add = |s: Value, file: String| {
                if !s.is_null() {
                    let mut s = s;
                    if let Some(o) = s.as_object_mut() {
                        o.insert("source".into(), json!(id));
                        o.insert("file".into(), json!(file));
                    }
                    servers.push(s);
                }
            };
            let result: Result<(), String> = (|| {
                if *id == "claude-desktop" {
                    let j: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
                    if let Some(m) = j.get("mcpServers").and_then(Value::as_object) {
                        for (n, e) in m {
                            add(from_json_entry(n, e), f.to_string_lossy().into_owned());
                        }
                    }
                } else if *id == "claude-code" {
                    let j: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
                    if let Some(m) = j.get("mcpServers").and_then(Value::as_object) {
                        for (n, e) in m {
                            add(from_json_entry(n, e), f.to_string_lossy().into_owned());
                        }
                    }
                    if let Some(projects) = j.get("projects").and_then(Value::as_object) {
                        for (dir, p) in projects {
                            if let Some(m) = p.get("mcpServers").and_then(Value::as_object) {
                                for (n, e) in m {
                                    add(
                                        from_json_entry(n, e),
                                        format!("{} › {dir}", f.to_string_lossy()),
                                    );
                                }
                            }
                            let mf = Path::new(dir).join(".mcp.json");
                            let Some(mt) = read_text(&mf) else { continue };
                            src_files.push(json!(mf.to_string_lossy()));
                            if let Ok(v) = serde_json::from_str::<Value>(&mt) {
                                if let Some(m) = v.get("mcpServers").and_then(Value::as_object) {
                                    for (n, e) in m {
                                        add(
                                            from_json_entry(n, e),
                                            mf.to_string_lossy().into_owned(),
                                        );
                                    }
                                }
                            }
                        }
                    }
                } else if *id == "chatgpt" {
                    let t = parse_toml(&text)?;
                    if let Some(m) = t.get("mcp_servers").and_then(Value::as_object) {
                        for (n, e) in m {
                            add(from_codex_entry(n, e), f.to_string_lossy().into_owned());
                        }
                    }
                } else {
                    let t = parse_toml(&text)?;
                    if let Some(list) = t.get("mcp_servers").and_then(Value::as_array) {
                        for e in list {
                            add(from_vibe_entry(e), f.to_string_lossy().into_owned());
                        }
                    }
                }
                Ok(())
            })();
            if let Err(_e) = result {
                error = format!("Fichier illisible : {}", f.to_string_lossy());
            }
        }
        // the same server seen twice (user scope and a project) is shown once
        let mut seen: Vec<String> = Vec::new();
        servers.retain(|s| {
            let k = format!(
                "[{},{},{},{}]",
                s.get("name").and_then(Value::as_str).unwrap_or(""),
                s.get("command").and_then(Value::as_str).unwrap_or(""),
                s.get("args").map(|a| a.to_string()).unwrap_or_default(),
                s.get("url").and_then(Value::as_str).unwrap_or(""),
            );
            if seen.contains(&k) {
                false
            } else {
                seen.push(k);
                true
            }
        });
        out.push(json!({
            "id": id,
            "label": label,
            "files": src_files,
            "servers": servers,
            "error": error,
        }));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_toml_subset() {
        let t = parse_toml(
            "# comment\n[mcp_servers.foo]\ncommand = \"npx\"\nargs = [\"-y\", \"@x/y\"]\nenv = { TOKEN = \"a\", N = 2 }\n\n[[list]]\nname = \"a\"\n\n[[list]]\nname = \"b\"\n",
        )
        .unwrap();
        assert_eq!(t["mcp_servers"]["foo"]["command"], "npx");
        assert_eq!(t["mcp_servers"]["foo"]["args"][1], "@x/y");
        assert_eq!(t["mcp_servers"]["foo"]["env"]["N"], 2);
        assert_eq!(t["list"].as_array().unwrap().len(), 2);
        assert_eq!(t["list"][1]["name"], "b");
    }

    #[test]
    fn turns_json_and_codex_entries_into_servers() {
        let s = from_json_entry(
            "Notion",
            &json!({ "command": "npx", "args": ["-y", "@notionhq/notion-mcp-server"] }),
        );
        assert_eq!(s["transport"], "stdio");
        assert_eq!(s["command"], "npx");
        let h = from_json_entry(
            "Remote",
            &json!({ "url": "https://x.test/mcp", "headers": { "Authorization": "Bearer t" } }),
        );
        assert_eq!(h["transport"], "http");
        let c = from_codex_entry("Codex", &json!({ "command": "uvx", "enabled": false }));
        assert_eq!(c["disabled"], true);
        let v = from_vibe_entry(
            &json!({ "name": "Vibe", "url": "https://y.test/mcp", "auth": { "type": "oauth" } }),
        );
        assert_eq!(v["unsupported"], "oauth");
    }

    #[test]
    fn expands_environment_variables() {
        std::env::set_var("NEMOS_TEST_EXPAND", "abc");
        assert_eq!(expand(&json!("x-${NEMOS_TEST_EXPAND}-y")), "x-abc-y");
        assert_eq!(
            expand(&json!("${NEMOS_TEST_MISSING:-fallback}")),
            "fallback"
        );
    }
}
