// "Inspiration", in the skills section: SKILL.md files of the most starred GitHub repositories that
// call themselves skill collections. Public search without a token (10 searches a minute, 60 other
// calls an hour), kept a day in the data folder. A skill is third-party text that will instruct the
// AI: the page shows it whole before it is installed, and only that text is kept, never a script.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use percent_encoding::{utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};
use serde_json::{json, Value};
use sha1::{Digest, Sha1};

use crate::{casquettes, frontmatter};

const TOPICS: [&str; 2] = ["claude-skills", "agent-skills"];
const WANTED: usize = 50;
// a skill has no stars of its own: without a cap, one big collection would be the whole list
const PER_REPO: usize = 5;
const TREES_MAX: usize = 30;
const FILE_MAX: usize = 100_000;
const TREE_MAX: usize = 8_000_000;
const DAY_MS: i64 = 24 * 3600 * 1000;
const SEGMENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

const OFFLINE: &str = "Impossible de joindre GitHub. Vérifie ta connexion, puis réessaie.";
const LIMITED: &str = "GitHub limite les recherches. Réessaie dans une heure.";

fn cache_file(data_dir: &Path) -> PathBuf {
    data_dir.join("skills-inspiration.json")
}

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}

fn cached(data_dir: &Path) -> Value {
    std::fs::read_to_string(cache_file(data_dir))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null)
}

fn encode_path(path: &str) -> String {
    path.split('/')
        .map(|s| utf8_percent_encode(s, SEGMENT).to_string())
        .collect::<Vec<_>>()
        .join("/")
}

async fn fetch(client: &reqwest::Client, url: &str, max: usize) -> Result<String, &'static str> {
    let mut res = client
        .get(url)
        .header("User-Agent", "Nemos")
        .timeout(Duration::from_secs(15))
        .send()
        .await
        .map_err(|_| OFFLINE)?;
    let status = res.status().as_u16();
    if status == 403 || status == 429 {
        return Err(LIMITED);
    }
    if !res.status().is_success() {
        return Err("GitHub n'a pas répondu comme prévu.");
    }
    let mut body = Vec::new();
    while let Some(chunk) = res.chunk().await.map_err(|_| OFFLINE)? {
        body.extend_from_slice(&chunk);
        if body.len() > max {
            return Err("Ce fichier est trop gros.");
        }
    }
    String::from_utf8(body).map_err(|_| "Ce fichier n'est pas du texte.")
}

/// The repositories of both searches, once each, most starred first.
fn repositories(searches: &[Value]) -> Vec<Value> {
    let mut seen = HashSet::new();
    let mut out: Vec<Value> = searches
        .iter()
        .flat_map(|s| s["items"].as_array().cloned().unwrap_or_default())
        .filter(|r| {
            let name = text(r, "full_name");
            let valid = name.split('/').count() == 2
                && name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_./".contains(c))
                && !name.contains("..");
            valid && !text(r, "default_branch").is_empty() && seen.insert(name.to_owned())
        })
        .collect();
    out.sort_by_key(|r| std::cmp::Reverse(r["stargazers_count"].as_u64().unwrap_or(0)));
    out
}

/// The `SKILL.md` files of a repository tree, the least nested first, examples left out.
fn skill_paths(tree: &Value) -> Vec<String> {
    let mut paths: Vec<String> = tree["tree"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|e| text(e, "type") == "blob")
        .map(|e| text(e, "path").to_owned())
        .filter(|p| p == "SKILL.md" || p.ends_with("/SKILL.md"))
        .filter(|p| {
            !p.to_lowercase()
                .split('/')
                .any(|s| matches!(s, "template" | "templates" | "examples" | "test" | "tests"))
        })
        .collect();
    paths.sort_by_key(|p| (p.matches('/').count(), p.clone()));
    paths.truncate(PER_REPO);
    paths
}

/// One list entry from a skill's text, None when it has no instructions.
fn entry(repo: &Value, path: &str, raw: &str) -> Option<Value> {
    let (meta, body) = frontmatter::parse(raw);
    if body.is_empty() {
        return None;
    }
    let full = text(repo, "full_name");
    let folder = path
        .rsplit('/')
        .nth(1)
        .unwrap_or_else(|| full.rsplit('/').next().unwrap_or(full));
    let name = match text(&meta, "name").trim() {
        "" => folder,
        n => n,
    };
    let about = match text(&meta, "description") {
        "" => text(repo, "description"),
        d => d,
    };
    let branch = encode_path(text(repo, "default_branch"));
    let path = encode_path(path);
    Some(json!({
        "id": format!("{full}/{path}"),
        "name": name.chars().take(casquettes::NAME_MAX).collect::<String>(),
        "about": frontmatter::one_line(about, 200),
        "repo": full,
        "stars": repo["stargazers_count"],
        "url": format!("https://github.com/{full}/blob/{branch}/{path}"),
        "raw": format!("https://raw.githubusercontent.com/{full}/{branch}/{path}"),
    }))
}

/// `(entries, complete)`: a limit reached midway keeps what was found.
async fn collect() -> Result<(Vec<Value>, bool), &'static str> {
    let client = reqwest::Client::new();
    let mut searches = Vec::new();
    for topic in TOPICS {
        let url = format!("https://api.github.com/search/repositories?q=topic:{topic}&sort=stars&order=desc&per_page=40");
        let body = fetch(&client, &url, TREE_MAX).await?;
        searches.push(serde_json::from_str(&body).unwrap_or(Value::Null));
    }
    let mut items = Vec::new();
    for repo in repositories(&searches).iter().take(TREES_MAX) {
        if items.len() >= WANTED {
            break;
        }
        let full = text(repo, "full_name");
        let branch = encode_path(text(repo, "default_branch"));
        let url = format!("https://api.github.com/repos/{full}/git/trees/{branch}?recursive=1");
        let tree: Value = match fetch(&client, &url, TREE_MAX).await {
            Ok(body) => serde_json::from_str(&body).unwrap_or(Value::Null),
            Err(e) if e == LIMITED || e == OFFLINE => {
                if items.is_empty() {
                    return Err(e);
                }
                return Ok((items, false));
            }
            // an empty or huge repository only loses its own skills
            Err(_) => continue,
        };
        let tasks: Vec<_> = skill_paths(&tree)
            .into_iter()
            .map(|path| {
                let client = client.clone();
                let url = format!(
                    "https://raw.githubusercontent.com/{full}/{branch}/{}",
                    encode_path(&path)
                );
                tokio::spawn(async move { (path, fetch(&client, &url, FILE_MAX).await) })
            })
            .collect();
        for task in tasks {
            if let Ok((path, Ok(raw))) = task.await {
                items.extend(entry(repo, &path, &raw));
            }
        }
    }
    items.truncate(WANTED);
    Ok((items, true))
}

/// What the page shows: each entry with its "Installé" state.
fn view(data_dir: &Path, cache: &Value, message: &str) -> Value {
    let installed: HashSet<String> = casquettes::all(data_dir)
        .iter()
        .map(|c| text(c, "origin").to_owned())
        .collect();
    let items: Vec<Value> = cache["items"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|i| {
            let mut i = i.clone();
            i["installed"] = json!(installed.contains(text(&i, "url")));
            i
        })
        .collect();
    json!({ "items": items, "at": cache["at"], "message": message })
}

pub async fn list(data_dir: &Path) -> Value {
    let cache = cached(data_dir);
    let now = chrono::Utc::now().timestamp_millis();
    if now < cache["until"].as_i64().unwrap_or(0) {
        return view(data_dir, &cache, "");
    }
    let found = tokio::time::timeout(Duration::from_secs(90), collect())
        .await
        .unwrap_or(Err(OFFLINE));
    match found {
        Ok((items, complete)) if !items.is_empty() => {
            let until = now + if complete { DAY_MS } else { DAY_MS / 24 };
            let cache = json!({ "at": now, "until": until, "items": items });
            let _ = std::fs::create_dir_all(data_dir);
            let _ = std::fs::write(cache_file(data_dir), cache.to_string());
            view(data_dir, &cache, "")
        }
        Ok(_) => view(
            data_dir,
            &cache,
            "Aucun skill trouvé sur GitHub pour le moment.",
        ),
        // yesterday's list is better than nothing
        Err(e) => view(data_dir, &cache, e),
    }
}

fn sha(s: &str) -> String {
    Sha1::digest(s.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A listed entry and its text as GitHub has it now. Only listed addresses are ever fetched.
async fn read_skill(data_dir: &Path, id: &str) -> Result<(Value, String), &'static str> {
    let item = cached(data_dir)["items"]
        .as_array()
        .and_then(|a| a.iter().find(|i| text(i, "id") == id).cloned())
        .ok_or("Ce skill n'est plus dans la liste : recharge-la.")?;
    let raw = fetch(&reqwest::Client::new(), text(&item, "raw"), FILE_MAX).await?;
    Ok((item, raw))
}

/// The whole file, to read before installing: `{ text, sha }`.
pub async fn preview(data_dir: &Path, id: &str) -> Value {
    match read_skill(data_dir, id).await {
        Ok((_, raw)) => json!({ "text": raw, "sha": sha(&raw) }),
        Err(e) => json!({ "error": e }),
    }
}

fn store(data_dir: &Path, item: &Value, raw: &str) -> Value {
    let (_, body) = frontmatter::parse(raw);
    let r = casquettes::create(
        data_dir,
        &json!({ "name": item["name"], "about": item["about"], "consigne": body }),
    );
    if let Some(id) = r["casquette"]["id"].as_str() {
        casquettes::set_origin(data_dir, id, text(item, "url"));
    }
    r
}

/// Installs the text that was shown, and nothing else.
pub async fn install(data_dir: &Path, id: &str, seen: &str) -> Value {
    match read_skill(data_dir, id).await {
        Ok((_, raw)) if sha(&raw) != seen => {
            json!({ "error": "Le fichier a changé depuis que tu l'as lu : relis-le." })
        }
        Ok((item, raw)) => store(data_dir, &item, &raw),
        Err(e) => json!({ "error": e }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo(name: &str, stars: u64) -> Value {
        json!({ "full_name": name, "default_branch": "main", "stargazers_count": stars, "description": "Repo" })
    }

    #[test]
    fn merges_the_searches_by_stars() {
        let a = json!({ "items": [repo("a/one", 5), repo("b/two", 50)] });
        let b = json!({ "items": [repo("a/one", 5), repo("../x", 99), repo("c/three", 10)] });
        let names: Vec<String> = repositories(&[a, b])
            .iter()
            .map(|r| text(r, "full_name").to_owned())
            .collect();
        assert_eq!(names, ["b/two", "c/three", "a/one"]);
    }

    #[test]
    fn picks_the_skill_files_of_a_tree() {
        let blob = |p: &str| json!({ "type": "blob", "path": p });
        let tree = json!({ "tree": [blob("skills/a/SKILL.md"), blob("SKILL.md"), blob("template/SKILL.md"), blob("skills/a/run.py"), blob("x/NOTSKILL.md")] });
        assert_eq!(skill_paths(&tree), ["SKILL.md", "skills/a/SKILL.md"]);
    }

    #[test]
    fn stores_the_text_as_a_skill_with_its_origin() {
        let data = tempfile::tempdir().unwrap();
        let raw = "---\nname: pdf\ndescription: Reads PDFs\n---\nRead the file.\n";
        let item = entry(&repo("a/one", 5), "skills/my pdf/SKILL.md", raw).unwrap();
        assert_eq!(
            item["url"],
            "https://github.com/a/one/blob/main/skills/my%20pdf/SKILL.md"
        );
        store(data.path(), &item, raw);
        let saved = &casquettes::all(data.path())[0];
        assert_eq!(saved["consigne"], "Read the file.");
        assert_eq!(saved["origin"], item["url"]);
        let cache = json!({ "items": [item] });
        assert_eq!(view(data.path(), &cache, "")["items"][0]["installed"], true);
    }
}
