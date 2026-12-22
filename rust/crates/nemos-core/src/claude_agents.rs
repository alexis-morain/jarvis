// Claude Code agents on this computer (#353): `~/.claude/agents/*.md` (the user's own) and
// `<project>/.claude/agents/*.md` for every project of `~/.claude.json`. Read only, never written;
// the page imports the ones ticked. Port of claude-agents.js.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::js::string;

const MAX_FILES: usize = 100;
const MAX_SIZE: u64 = 200 * 1024;
const MAX_PROJECTS: usize = 200;

fn home() -> PathBuf {
    std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_default()
}

/// The folders to scan: the user's own agents, then each project's (claude-agents.js `dirs`).
fn dirs(env: &std::collections::HashMap<String, String>) -> Vec<(PathBuf, String)> {
    let home = home();
    let config_dir = env.get("CLAUDE_CONFIG_DIR").cloned();
    let base = config_dir
        .clone()
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".claude"));
    let mut out = vec![(base.join("agents"), String::new())];
    // CLAUDE_CONFIG_DIR is the folder itself and holds .claude.json; without it, it is next to ~/.claude
    let json_root = config_dir
        .map(PathBuf::from)
        .unwrap_or_else(|| home.clone());
    if let Ok(text) = std::fs::read_to_string(json_root.join(".claude.json")) {
        if let Ok(j) = serde_json::from_str::<Value>(&text) {
            if let Some(projects) = j.get("projects").and_then(Value::as_object) {
                for p in projects.keys().take(MAX_PROJECTS) {
                    let scope = Path::new(p)
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| p.clone());
                    out.push((Path::new(p).join(".claude").join("agents"), scope));
                }
            }
        }
    }
    out
}

/// `[{ file, scope, name, description, persona }]` (claude-agents.js `scan`).
pub fn scan(env: &std::collections::HashMap<String, String>) -> Vec<Value> {
    let home = home();
    let shown = |f: &str| -> String {
        let h = home.to_string_lossy();
        if !h.is_empty() && f.starts_with(h.as_ref()) {
            format!("~{}", &f[h.len()..])
        } else {
            f.to_owned()
        }
    };
    let mut out: Vec<Value> = Vec::new();
    let mut seen: HashSet<PathBuf> = HashSet::new();
    for (dir, scope) in dirs(env) {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut names: Vec<String> = rd
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| {
                crate::regex_once::optional_regex(r"(?i)\.md$")
                    .unwrap()
                    .is_match(n)
            })
            .collect();
        names.sort();
        for n in names {
            if out.len() >= MAX_FILES {
                return out;
            }
            let f = dir.join(&n);
            let Ok(real) = std::fs::canonicalize(&f) else {
                continue;
            };
            let Ok(st) = std::fs::metadata(&real) else {
                continue;
            };
            if !st.is_file() || st.len() > MAX_SIZE || seen.contains(&real) {
                continue;
            }
            seen.insert(real.clone());
            let Ok(text) = std::fs::read_to_string(&real) else {
                continue;
            };
            let (meta, body) = crate::frontmatter::parse(&text);
            let fallback = crate::regex_once::optional_regex(r"(?i)\.md$")
                .unwrap()
                .replace(&n, "")
                .to_string();
            let name: String = {
                let m = string(meta.get("name"));
                let s = if m.trim().is_empty() { fallback } else { m };
                s.trim().chars().take(40).collect()
            };
            let persona = [string(meta.get("description")), body]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("\n\n")
                .trim()
                .to_owned();
            if name.is_empty() || persona.is_empty() {
                continue;
            }
            out.push(json!({
                "file": shown(&f.to_string_lossy()),
                "scope": scope,
                "name": name,
                "description": string(meta.get("description")).chars().take(300).collect::<String>(),
                "persona": persona
            }));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scans_a_folder_of_agents() {
        let dir = tempfile::tempdir().unwrap();
        let agents = dir.path().join("agents");
        std::fs::create_dir_all(&agents).unwrap();
        std::fs::write(
            agents.join("relecteur.md"),
            "---\nname: Relecteur\ndescription: Relit mes textes.\n---\nTu relis mes textes.\n",
        )
        .unwrap();
        let mut env = std::collections::HashMap::new();
        env.insert(
            "CLAUDE_CONFIG_DIR".to_owned(),
            dir.path().to_string_lossy().to_string(),
        );
        let list = scan(&env);
        assert_eq!(list.len(), 1);
        assert_eq!(string(list[0].get("name")), "Relecteur");
    }
}
