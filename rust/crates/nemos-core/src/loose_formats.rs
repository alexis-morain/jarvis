// Readers for the config files of other apps: the subset of YAML they use, and JSON with comments
// (JSON5 as written by hand). No new dependency, and a file they can't read is only skipped.

use serde_json::{Map, Value};

// ---- JSON with comments, trailing commas, bare or single-quoted keys ----

pub fn parse_json5(src: &str) -> Option<Value> {
    let c: Vec<char> = src
        .strip_prefix('\u{feff}')
        .unwrap_or(src)
        .chars()
        .collect();
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        if ch == '"' || ch == '\'' {
            i += 1;
            out.push('"');
            while i < c.len() && c[i] != ch {
                if c[i] == '\\' && i + 1 < c.len() {
                    // \' is not JSON; every other escape is kept as written
                    if c[i + 1] != '\'' {
                        out.push('\\');
                    }
                    out.push(c[i + 1]);
                    i += 2;
                    continue;
                }
                if c[i] == '"' {
                    out.push('\\');
                }
                out.push(c[i]);
                i += 1;
            }
            out.push('"');
            i += 1;
        } else if ch == '/' && c.get(i + 1) == Some(&'/') {
            while i < c.len() && c[i] != '\n' {
                i += 1;
            }
        } else if ch == '/' && c.get(i + 1) == Some(&'*') {
            i += 2;
            while i < c.len() && !(c[i] == '*' && c.get(i + 1) == Some(&'/')) {
                i += 1;
            }
            i += 2;
        } else if ch == '}' || ch == ']' {
            let kept = out.trim_end().len();
            out.truncate(kept);
            if out.ends_with(',') {
                out.pop();
            }
            out.push(ch);
            i += 1;
        } else if (ch.is_ascii_alphabetic() || ch == '_' || ch == '$')
            // the exponent of a number is not a bare key
            && !out.ends_with(|c: char| c.is_ascii_digit())
        {
            let start = i;
            while i < c.len() && (c[i].is_ascii_alphanumeric() || matches!(c[i], '_' | '$' | '-')) {
                i += 1;
            }
            let word: String = c[start..i].iter().collect();
            if matches!(word.as_str(), "true" | "false" | "null") {
                out.push_str(&word);
            } else {
                out.push('"');
                out.push_str(&word);
                out.push('"');
            }
        } else {
            out.push(ch);
            i += 1;
        }
    }
    serde_json::from_str(&out).ok()
}

// ---- YAML: block maps and lists, flow collections, quoted and block scalars ----

struct Line {
    indent: usize,
    text: String,
    raw: String,
}

pub fn parse_yaml(src: &str) -> Value {
    let lines: Vec<Line> = src
        .strip_prefix('\u{feff}')
        .unwrap_or(src)
        .lines()
        .map(|l| {
            let text = l.trim_start_matches(' ');
            Line {
                indent: l.len() - text.len(),
                text: text.trim_end().to_owned(),
                raw: l.to_owned(),
            }
        })
        .collect();
    let mut p = Yaml {
        lines,
        i: 0,
        depth: 0,
    };
    p.block(0)
}

struct Yaml {
    lines: Vec<Line>,
    i: usize,
    depth: usize,
}

fn is_item(t: &str) -> bool {
    t == "-" || t.starts_with("- ")
}

/// `key: rest` (the key possibly quoted), None for anything else.
fn split_key(t: &str) -> Option<(String, String)> {
    if let Some(q) = t.chars().next().filter(|c| *c == '"' || *c == '\'') {
        let end = t[1..].find(q)? + 1;
        let rest = t[end + 1..].trim_start().strip_prefix(':')?;
        return Some((t[1..end].to_owned(), rest.trim().to_owned()));
    }
    if t.starts_with(['{', '[']) {
        return None;
    }
    let at = t
        .match_indices(':')
        .map(|(n, _)| n)
        .find(|n| t[n + 1..].is_empty() || t[n + 1..].starts_with(' '))?;
    Some((t[..at].trim().to_owned(), t[at + 1..].trim().to_owned()))
}

impl Yaml {
    fn skip(&mut self) {
        while self.i < self.lines.len() {
            let t = &self.lines[self.i].text;
            if t.is_empty() || t.starts_with('#') || t == "---" {
                self.i += 1;
            } else {
                break;
            }
        }
    }

    /// The map or list starting at the next line, if it is indented at least `min`.
    fn block(&mut self, min: usize) -> Value {
        self.skip();
        let Some(first) = self.lines.get(self.i) else {
            return Value::Null;
        };
        if first.indent < min || self.depth > 30 {
            return Value::Null;
        }
        let indent = first.indent;
        let list = is_item(&first.text);
        if !list && split_key(&first.text).is_none() {
            let v = scalar(&first.text);
            self.i += 1;
            return v;
        }
        self.depth += 1;
        let mut items = Vec::new();
        let mut map = Map::new();
        loop {
            self.skip();
            let Some(line) = self.lines.get(self.i) else {
                break;
            };
            if line.indent < indent || (line.indent == indent && is_item(&line.text) != list) {
                break;
            }
            if line.indent > indent {
                // a continuation this reader doesn't follow
                self.i += 1;
                continue;
            }
            if list {
                let rest = line.text[1..].trim_start().to_owned();
                if rest.is_empty() {
                    self.i += 1;
                    items.push(self.block(indent + 1));
                } else if split_key(&rest).is_some() || is_item(&rest) {
                    // "- key: value": read the line again as the first of a deeper block
                    let shift = line.text.len() - rest.len();
                    let l = &mut self.lines[self.i];
                    l.indent += shift;
                    l.text = rest;
                    items.push(self.block(indent + shift));
                } else {
                    self.i += 1;
                    items.push(self.value(&rest, indent));
                }
            } else {
                let Some((key, rest)) = split_key(&line.text) else {
                    self.i += 1;
                    continue;
                };
                self.i += 1;
                let v = if rest.is_empty() || rest.starts_with('#') || rest.starts_with('&') {
                    self.skip();
                    match self.lines.get(self.i) {
                        // a list may sit at its key's own indentation
                        Some(n) if n.indent == indent && is_item(&n.text) => self.block(indent),
                        _ => self.block(indent + 1),
                    }
                } else {
                    self.value(&rest, indent)
                };
                map.insert(key, v);
            }
        }
        self.depth -= 1;
        if list {
            Value::Array(items)
        } else {
            Value::Object(map)
        }
    }

    /// A value written after its key: a block scalar or something on the line.
    fn value(&mut self, rest: &str, indent: usize) -> Value {
        if !rest.starts_with(['|', '>']) {
            return scalar(rest);
        }
        let folded = rest.starts_with('>');
        let mut body: Vec<&str> = Vec::new();
        let mut pad = 0;
        while let Some(l) = self.lines.get(self.i) {
            if !l.text.is_empty() && l.indent <= indent {
                break;
            }
            if pad == 0 && !l.text.is_empty() {
                pad = l.indent;
            }
            body.push(l.raw.get(pad..).unwrap_or(""));
            self.i += 1;
        }
        let text = body.join(if folded { " " } else { "\n" });
        Value::String(text.trim().to_owned())
    }
}

/// One value on a line.
fn scalar(t: &str) -> Value {
    if t.starts_with(['{', '[']) {
        let chars: Vec<char> = t.chars().collect();
        return flow(&chars, &mut 0, 0);
    }
    if let Some(q) = t.chars().next().filter(|c| *c == '"' || *c == '\'') {
        let chars: Vec<char> = t.chars().collect();
        return Value::String(quoted(&chars, &mut 0, q));
    }
    let t = t.split(" #").next().unwrap_or("").trim();
    plain(t)
}

fn plain(t: &str) -> Value {
    match t {
        "" | "~" | "null" => Value::Null,
        "true" => Value::Bool(true),
        "false" => Value::Bool(false),
        _ => Value::String(t.to_owned()),
    }
}

fn quoted(c: &[char], i: &mut usize, q: char) -> String {
    let mut out = String::new();
    *i += 1;
    while *i < c.len() {
        if c[*i] == '\\' && q == '"' && *i + 1 < c.len() {
            out.push(match c[*i + 1] {
                'n' => '\n',
                't' => '\t',
                other => other,
            });
            *i += 2;
        } else if c[*i] == q {
            *i += 1;
            // '' is a quote inside a single-quoted value
            if q == '\'' && c.get(*i) == Some(&'\'') {
                out.push('\'');
                *i += 1;
                continue;
            }
            break;
        } else {
            out.push(c[*i]);
            *i += 1;
        }
    }
    out
}

fn flow(c: &[char], i: &mut usize, depth: usize) -> Value {
    let space = |i: &mut usize| {
        while *i < c.len() && (c[*i].is_whitespace() || c[*i] == ',') {
            *i += 1;
        }
    };
    space(i);
    if depth > 20 || *i >= c.len() {
        *i = c.len();
        return Value::Null;
    }
    match c[*i] {
        '[' => {
            *i += 1;
            let mut a = Vec::new();
            loop {
                space(i);
                if *i >= c.len() || c[*i] == ']' {
                    break;
                }
                let before = *i;
                a.push(flow(c, i, depth + 1));
                if *i == before {
                    *i += 1;
                }
            }
            *i += 1;
            Value::Array(a)
        }
        '{' => {
            *i += 1;
            let mut m = Map::new();
            loop {
                space(i);
                if *i >= c.len() || c[*i] == '}' {
                    break;
                }
                let q = c[*i];
                let key = if q == '"' || q == '\'' {
                    quoted(c, i, q)
                } else {
                    let start = *i;
                    while *i < c.len() && !matches!(c[*i], ':' | ',' | '}') {
                        *i += 1;
                    }
                    c[start..*i].iter().collect::<String>().trim().to_owned()
                };
                while *i < c.len() && c[*i] == ' ' {
                    *i += 1;
                }
                let v = if c.get(*i) == Some(&':') {
                    *i += 1;
                    flow(c, i, depth + 1)
                } else {
                    Value::Null
                };
                m.insert(key, v);
            }
            *i += 1;
            Value::Object(m)
        }
        q @ ('"' | '\'') => Value::String(quoted(c, i, q)),
        _ => {
            let start = *i;
            while *i < c.len() && !matches!(c[*i], ',' | ']' | '}') {
                *i += 1;
            }
            plain(c[start..*i].iter().collect::<String>().trim())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_json_with_comments_and_bare_keys() {
        let v = parse_json5(
            "// c\n{ agents: { 'a-b': \"x // y\", /* z */ list: [1, 2,], }, on: true, }",
        )
        .unwrap();
        assert_eq!(v["agents"]["a-b"], "x // y");
        assert_eq!(v["agents"]["list"], json!([1, 2]));
        assert_eq!(v["on"], true);
    }

    #[test]
    fn reads_the_yaml_of_config_files() {
        let v = parse_yaml(
            "# c\nmodel:\n  default: \"a/b\"  # x\n  provider: auto\nlist:\n- name: one\n  url: http://x.test:1/v1\n- name: 'two'\nmcp_servers:\n  t:\n    command: uvx\n    args: [\"-y\", pkg]\n    env: {A: b}\nnote: |\n  l1\n  l2\n",
        );
        assert_eq!(v["model"]["default"], "a/b");
        assert_eq!(v["model"]["provider"], "auto");
        assert_eq!(v["list"][0]["url"], "http://x.test:1/v1");
        assert_eq!(v["list"][1]["name"], "two");
        assert_eq!(v["mcp_servers"]["t"]["args"], json!(["-y", "pkg"]));
        assert_eq!(v["mcp_servers"]["t"]["env"]["A"], "b");
        assert_eq!(v["note"], "l1\nl2");
    }
}
