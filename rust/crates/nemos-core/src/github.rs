// GitHub issues and pull requests of a Code session's repository (#570), through GitHub's public API: no token,
// only the remote found by git in the session's folder. The anonymous API allows 60 requests an hour per address:
// answers are cached a few minutes, failures a few seconds.

use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::js::string;

const CACHE: Duration = Duration::from_secs(180);
const ERROR_CACHE: Duration = Duration::from_secs(30);
const MAX_ITEMS: usize = 50;

fn re(p: &str) -> &'static regex::Regex {
    crate::regex_once::optional_regex(p).unwrap()
}

/// (owner, repo) of a git remote on github.com, any other address is None.
fn parse_repo(raw: &str) -> Option<(String, String)> {
    let c = re(r"(?i)^(?:(?:https?|git|ssh)://(?:[^@/\s]+@)?(?:www\.)?github\.com(?::\d+)?/|(?:[^@/\s]+@)?github\.com:)([a-z0-9](?:[a-z0-9-]{0,37}[a-z0-9])?)/([\w.-]{1,100}?)(?:\.git)?/?$")
        .captures(raw.trim())?;
    let repo = c[2].to_owned();
    (!repo.chars().all(|x| x == '.')).then(|| (c[1].to_owned(), repo))
}

/// The repository on GitHub a folder was cloned from.
pub(crate) async fn repo_of(folder: &Path) -> Option<(String, String)> {
    let folder = folder.to_string_lossy();
    if folder.is_empty() {
        return None;
    }
    parse_repo(&git(&folder, &["config", "--get", "remote.origin.url"]).await)
}

/// The issues and PRs of a session: "#123" in its title, or a number standing alone in the branch of its
/// folder (claude/feat-570-github), never the parts of a version such as 1.59.0.
fn numbers_of(title: &str, branch: &str) -> BTreeSet<u64> {
    let titles = re(r"#(\d{1,7})\b")
        .captures_iter(title)
        .filter_map(|c| c[1].parse().ok());
    let branches = branch
        .split(['/', '_', '-'])
        .filter(|p| p.len() <= 7 && p.bytes().all(|b| b.is_ascii_digit()))
        .filter_map(|p| p.parse().ok());
    titles.chain(branches).filter(|n| *n > 0).collect()
}

/// One git value of a folder, "" when git fails or is absent.
async fn git(folder: &str, args: &[&str]) -> String {
    let run = crate::local_engine::quiet("git")
        .arg("-C")
        .arg(folder)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .kill_on_drop(true)
        .output();
    match tokio::time::timeout(Duration::from_secs(5), run).await {
        Ok(Ok(o)) if o.status.success() => String::from_utf8_lossy(&o.stdout)
            .lines()
            .next()
            .unwrap_or("")
            .trim()
            .to_owned(),
        _ => String::new(),
    }
}

fn failure(status: u16, remaining: &str) -> String {
    match status {
        404 => "Dépôt introuvable ou privé : l'API publique GitHub ne le montre pas sans jeton."
            .to_owned(),
        429 => LIMIT.to_owned(),
        403 if remaining == "0" => LIMIT.to_owned(),
        _ => format!("GitHub a répondu une erreur ({status})."),
    }
}
const LIMIT: &str =
    "Limite de l'API GitHub atteinte (60 requêtes par heure sans jeton) : réessaie plus tard.";

/// One answer of the public API, with a readable reason when it fails.
pub(crate) async fn get_json(path: &str) -> Result<Value, String> {
    let res = reqwest::Client::new()
        .get(format!("https://api.github.com/repos/{path}"))
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", "Nemos")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|_| "Impossible de joindre GitHub : vérifie la connexion.".to_owned())?;
    if !res.status().is_success() {
        let left = res.headers().get("x-ratelimit-remaining");
        let left = left.and_then(|v| v.to_str().ok()).unwrap_or("");
        return Err(failure(res.status().as_u16(), left));
    }
    res.json().await.map_err(|_| UNREADABLE.to_owned())
}
pub(crate) const UNREADABLE: &str = "Réponse de GitHub illisible.";

async fn fetch(owner: &str, repo: &str, kind: &str) -> Result<Vec<Value>, String> {
    let path = format!(
        "{owner}/{repo}/{kind}?state=open&sort=updated&direction=desc&per_page={MAX_ITEMS}"
    );
    let raw = get_json(&path).await?;
    let list = raw.as_array().ok_or_else(|| UNREADABLE.to_owned())?;
    Ok(items_of(list, owner, repo, kind))
}

fn items_of(list: &[Value], owner: &str, repo: &str, kind: &str) -> Vec<Value> {
    let cut = |v: Option<&Value>, n: usize| -> String { string(v).chars().take(n).collect() };
    let page = if kind == "pulls" { "pull" } else { "issues" };
    list.iter()
        // the issues endpoint also lists the pull requests
        .filter(|x| kind == "pulls" || x.get("pull_request").is_none())
        .filter_map(|x| {
            let n = x.get("number").and_then(Value::as_u64).filter(|n| *n > 0)?;
            let title = string(x.get("title"));
            let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
            Some(json!({
                "number": n,
                "title": cut(Some(&json!(title)), 300),
                "url": format!("https://github.com/{owner}/{repo}/{page}/{n}"),
                "author": cut(x["user"].get("login"), 60),
                "updatedAt": cut(x.get("updated_at"), 30),
                "draft": x.get("draft") == Some(&json!(true)),
                "branch": if kind == "pulls" { cut(x["head"].get("ref"), 200) } else { String::new() },
            }))
        })
        .collect()
}

type Answer = Result<Vec<Value>, String>;
static LISTS: Mutex<Option<HashMap<String, (Instant, Answer)>>> = Mutex::new(None);

async fn list(owner: &str, repo: &str, kind: &str, refresh: bool) -> Answer {
    let key = format!("{owner}/{repo}:{kind}").to_lowercase();
    let hit = LISTS
        .lock()
        .unwrap()
        .as_ref()
        .and_then(|m| m.get(&key).cloned());
    if let Some((at, answer)) = hit.filter(|_| !refresh) {
        if at.elapsed() < if answer.is_err() { ERROR_CACHE } else { CACHE } {
            return answer;
        }
    }
    let answer = fetch(owner, repo, kind).await;
    LISTS
        .lock()
        .unwrap()
        .get_or_insert_with(HashMap::new)
        .insert(key, (Instant::now(), answer.clone()));
    answer
}

/// `kind`: "repo" (no request to GitHub), "issues" or "pulls".
pub async fn state(folder: &Path, kind: &str, title: &str, refresh: bool) -> Value {
    let folder = folder.to_string_lossy();
    let Some((owner, repo)) = repo_of(Path::new(folder.as_ref())).await else {
        return json!({ "repo": null, "kind": kind, "branch": "", "numbers": [], "items": [], "error": "" });
    };
    let branch = git(&folder, &["symbolic-ref", "--quiet", "--short", "HEAD"]).await;
    let numbers = numbers_of(title, &branch);
    let (mut items, error) = match kind {
        "repo" => (Vec::new(), String::new()),
        _ => match list(&owner, &repo, kind, refresh).await {
            Ok(items) => (items, String::new()),
            Err(e) => (Vec::new(), e),
        },
    };
    let pulls = kind == "pulls";
    for x in &mut items {
        // the session's PR: its number, or the folder is on its branch
        let mine = numbers.contains(&x["number"].as_u64().unwrap_or(0))
            || (pulls && !branch.is_empty() && x["branch"] == branch.as_str());
        x["current"] = json!(mine);
    }
    if pulls {
        items.sort_by_key(|x| x["current"] != json!(true));
    }
    json!({
        "repo": {
            "owner": owner, "repo": repo, "fullName": format!("{owner}/{repo}"),
            "url": format!("https://github.com/{owner}/{repo}"),
        },
        "kind": kind, "branch": branch, "numbers": numbers, "items": items, "error": error,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_repository_and_the_numbers() {
        let ok = Some(("nemos-suite".to_owned(), "nemos-desktop".to_owned()));
        for url in [
            "https://github.com/nemos-suite/nemos-desktop.git",
            "https://token@github.com/nemos-suite/nemos-desktop",
            "git@github.com:nemos-suite/nemos-desktop.git",
            "ssh://git@github.com/nemos-suite/nemos-desktop/",
        ] {
            assert_eq!(parse_repo(url), ok, "{url}");
        }
        for url in [
            "",
            "https://gitlab.com/a/b",
            "https://github.com.evil.org/a/b",
            "https://github.com/a/..",
        ] {
            assert_eq!(parse_repo(url), None, "{url}");
        }
        let n = numbers_of("Corrige #12 et #0", "claude/feat-570-github-1.59.0");
        assert_eq!(n.into_iter().collect::<Vec<_>>(), [12, 570]);
    }

    #[test]
    fn leaves_the_pull_requests_out_of_the_issues() {
        let raw = [
            json!({ "number": 3, "title": " a \n b ", "user": { "login": "x" } }),
            json!({ "number": 4, "title": "pr", "pull_request": {} }),
        ];
        let got = items_of(&raw, "o", "r", "issues");
        assert_eq!(got.len(), 1);
        assert_eq!(got[0]["title"], "a b");
        assert_eq!(got[0]["url"], "https://github.com/o/r/issues/3");
    }
}
