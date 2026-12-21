// The header of a Markdown file (SKILL.md, a Claude Code agent or command): "---", "key: value" lines,
// "---", then the body (#446). One reader for the page and the server (the ~/.claude scan). It reads
// the part of YAML these files use: plain or quoted values, values continued on indented lines, and
// block values "key: >" or "key: |" with their -, + and indent variants. Anything else is ignored.
// Port of public/frontmatter.js.

use regex::Regex;
use serde_json::{json, Value};

pub fn block_re() -> Regex {
    Regex::new(r"^([|>])([+-]?)(\d?)([+-]?)\s*(?:#.*)?$").unwrap()
}

fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start_matches([' ', '\t']).len()
}

fn unquote(v: &str) -> String {
    let dq = Regex::new(r#"(?s)^"((?:[^"\\]|\\.)*)"\s*(?:#.*)?$"#).unwrap();
    if let Some(c) = dq.captures(v) {
        let inner = c.get(1).map(|m| m.as_str()).unwrap_or("");
        let mut out = String::new();
        let mut chars = inner.chars().peekable();
        while let Some(ch) = chars.next() {
            if ch == '\\' {
                match chars.next() {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some(c @ ('"' | '\\' | '/')) => out.push(c),
                    Some(other) => {
                        out.push('\\');
                        out.push(other);
                    }
                    None => out.push('\\'),
                }
            } else {
                out.push(ch);
            }
        }
        return out;
    }
    let sq = Regex::new(r#"(?s)^'((?:[^']|'')*)'\s*(?:#.*)?$"#).unwrap();
    if let Some(c) = sq.captures(v) {
        return c
            .get(1)
            .map(|m| m.as_str())
            .unwrap_or("")
            .replace("''", "'");
    }
    Regex::new(r"\s+#.*$").unwrap().replace(v, "").into_owned()
}

/// `(meta, body)`, the same reader as the page's `.md` import.
pub fn parse(text: &str) -> (Value, String) {
    let clean = text.strip_prefix('\u{feff}').unwrap_or(text);
    let clean = Regex::new(r"\r\n?")
        .unwrap()
        .replace_all(clean, "\n")
        .into_owned();
    let re = Regex::new(r"(?s)^---[ \t]*\n([\s\S]*?)\n---[ \t]*(?:\n([\s\S]*))?$").unwrap();
    let Some(m) = re.captures(&clean) else {
        return (json!({}), clean.trim().to_owned());
    };
    let lines: Vec<String> = m
        .get(1)
        .map(|x| x.as_str())
        .unwrap_or("")
        .split('\n')
        .map(str::to_owned)
        .collect();
    let mut meta = serde_json::Map::new();
    let field = Regex::new(r"^([\w-]+):(?:[ \t]+(.*?))?[ \t]*$").unwrap();
    let mut i = 0;
    while i < lines.len() {
        let Some(f) = field.captures(&lines[i]) else {
            i += 1;
            continue;
        };
        let key = f.get(1).map(|m| m.as_str()).unwrap_or("").to_lowercase();
        let raw = f.get(2).map(|m| m.as_str()).unwrap_or("").to_owned();
        let mut more: Vec<String> = Vec::new();
        while i + 1 < lines.len()
            && (lines[i + 1].trim().is_empty() || indent_of(&lines[i + 1]) > 0)
        {
            i += 1;
            more.push(lines[i].clone());
        }
        while more.last().map(|l| l.trim().is_empty()).unwrap_or(false) {
            more.pop();
        }
        if let Some(b) = block_re().captures(&raw) {
            let pad = more
                .iter()
                .filter(|l| !l.trim().is_empty())
                .map(|l| indent_of(l))
                .min()
                .unwrap_or(0);
            let body: Vec<String> = more
                .iter()
                .map(|l| {
                    if l.trim().is_empty() {
                        String::new()
                    } else {
                        l.chars().skip(pad).collect()
                    }
                })
                .collect();
            if b.get(1).map(|m| m.as_str()) == Some("|") {
                meta.insert(key, json!(body.join("\n").trim()));
            } else {
                let mut paras: Vec<String> = Vec::new();
                let mut cur: Vec<String> = Vec::new();
                for l in &body {
                    if l.trim().is_empty() {
                        if !cur.is_empty() {
                            paras.push(cur.join(" "));
                            cur.clear();
                        }
                    } else {
                        cur.push(l.trim().to_owned());
                    }
                }
                if !cur.is_empty() {
                    paras.push(cur.join(" "));
                }
                meta.insert(key, json!(paras.join("\n")));
            }
            i += 1;
            continue;
        }
        let mut parts: Vec<String> = vec![raw];
        parts.extend(more.iter().map(|l| l.trim().to_owned()));
        let value = parts
            .into_iter()
            .filter(|x| !x.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        meta.insert(key, json!(unquote(value.trim())));
        i += 1;
    }
    (
        Value::Object(meta),
        m.get(2).map(|x| x.as_str()).unwrap_or("").trim().to_owned(),
    )
}

fn cut(t: &str, max: usize) -> String {
    let chars: Vec<char> = t.chars().collect();
    if chars.len() <= max {
        return t.to_owned();
    }
    let part: String = chars[..max - 1].iter().collect();
    let space = part.rfind(' ');
    let head = match space {
        Some(sp) if sp > max / 2 && chars.get(max - 1) != Some(&' ') => part[..sp].to_owned(),
        _ => part,
    };
    Regex::new(r"[\s,;:.(–-]+$")
        .unwrap()
        .replace(&head, "")
        .into_owned()
        + "…"
}

/// A description as the skill list and the model's index need it: one line, no leftover YAML marker.
pub fn one_line(s: &str, max: usize) -> String {
    let t = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if block_re().is_match(&t) {
        String::new()
    } else {
        cut(&t, if max == 0 { 10000 } else { max })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_frontmatter_with_quotes_and_blocks() {
        let (meta, body) =
            parse("---\nname: \"A\"\ndescription: >\n  une ligne\n  et une autre\n---\n\nCorps\n");
        assert_eq!(meta["name"], "A");
        assert_eq!(meta["description"], "une ligne et une autre");
        assert_eq!(body, "Corps");
    }

    #[test]
    fn keeps_a_literal_block() {
        let (meta, _) = parse("---\nbody: |\n  a\n  b\n---\nx");
        assert_eq!(meta["body"], "a\nb");
    }

    #[test]
    fn one_line_drops_a_yaml_marker_and_cuts() {
        assert_eq!(one_line(">", 120), "");
        assert_eq!(one_line("  a   b  ", 120), "a b");
        assert!(one_line("mot ".repeat(80).as_str(), 50).ends_with('…'));
    }
}
