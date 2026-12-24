// The issues of a session's repository as a timeline: what blocks what, read from GitHub, and the
// user's own arrangement, kept on this computer only. Nothing is ever written on GitHub.

use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{json, Map, Value};

use crate::github;
use crate::js::string;

const FILE: &str = "frise-issues.json";
const CACHE: Duration = Duration::from_secs(180);
/// The anonymous API allows 60 requests an hour: only this many issues are asked for their blockers.
const MAX_ASKED: usize = 15;
const MAX_CARDS: usize = 500;

type Cache = Mutex<Option<HashMap<String, (Instant, Value)>>>;
static CACHED: Cache = Mutex::new(None);

/// "Blocked by #3", "Bloqué par #3 et #4", "Depends on #5": the issues named after those words.
fn blockers_in(body: &str) -> BTreeSet<u64> {
    let re = crate::regex_once::optional_regex(
        r"(?i)(?:blocked\s+by|depends\s+on|bloqu[ée]e?s?\s+par|dépend\s+(?:de\s|d['’]))[\s:*_]*((?:#\d{1,7}(?:\s*(?:,|&|and\b|et\b)\s*)?)+)",
    )
    .unwrap();
    let number = crate::regex_once::optional_regex(r"#(\d+)").unwrap();
    re.captures_iter(body)
        .flat_map(|c| {
            number
                .captures_iter(c.get(1).map_or("", |m| m.as_str()))
                .filter_map(|n| n[1].parse().ok())
                .collect::<Vec<u64>>()
        })
        .collect()
}

fn card(x: &Value, owner: &str, repo: &str) -> Option<Value> {
    if x.get("pull_request").is_some() {
        return None;
    }
    let number = x.get("number").and_then(Value::as_u64).filter(|n| *n > 0)?;
    let short = |v: &Value, n: usize| string(Some(v)).chars().take(n).collect::<String>();
    let labels: Vec<String> = x["labels"]
        .as_array()
        .into_iter()
        .flatten()
        .take(4)
        .map(|l| short(&l["name"], 40))
        .collect();
    let parent = x["parent_issue_url"]
        .as_str()
        .and_then(|u| u.rsplit('/').next())
        .and_then(|n| n.parse::<u64>().ok());
    let blocked_by = blockers_in(x["body"].as_str().unwrap_or(""));
    Some(json!({
        "number": number,
        "title": short(&x["title"], 300),
        "url": format!("https://github.com/{owner}/{repo}/issues/{number}"),
        "labels": labels,
        "milestone": short(&x["milestone"]["title"], 80),
        "parent": parent,
        "blockedBy": blocked_by,
    }))
}

/// Only an open issue blocks: a number that is not in the list is closed, or is not one.
fn keep_open(cards: &mut [Value]) {
    let open: BTreeSet<u64> = cards.iter().filter_map(|c| c["number"].as_u64()).collect();
    for c in cards {
        let own = c["number"].as_u64().unwrap_or(0);
        if let Some(list) = c["blockedBy"].as_array_mut() {
            list.retain(|n| n.as_u64().is_some_and(|n| n != own && open.contains(&n)));
        }
    }
}

async fn fetch(owner: &str, repo: &str) -> Result<Value, String> {
    let raw = github::get_json(&format!("{owner}/{repo}/issues?state=open&per_page=100")).await?;
    let list = raw
        .as_array()
        .ok_or_else(|| github::UNREADABLE.to_owned())?;
    let mut cards: Vec<Value> = list.iter().filter_map(|x| card(x, owner, repo)).collect();
    // GitHub's own "blocked by" links: the list only counts them, each issue is asked for its own
    let waiting: Vec<u64> = list
        .iter()
        .filter(|x| x["issue_dependencies_summary"]["blocked_by"].as_u64() > Some(0))
        .filter_map(|x| x["number"].as_u64())
        .collect();
    let mut partial = list.len() >= 100 || waiting.len() > MAX_ASKED;
    for n in waiting.into_iter().take(MAX_ASKED) {
        let path = format!("{owner}/{repo}/issues/{n}/dependencies/blocked_by?per_page=50");
        let Ok(found) = github::get_json(&path).await else {
            partial = true;
            continue;
        };
        let Some(card) = cards.iter_mut().find(|c| c["number"] == n) else {
            continue;
        };
        if let Some(list) = card["blockedBy"].as_array_mut() {
            for b in found.as_array().into_iter().flatten() {
                // another repository's numbers would be taken for this one's
                let here = string(b.get("repository_url"))
                    .to_lowercase()
                    .ends_with(&format!("/{owner}/{repo}").to_lowercase());
                if here && !list.contains(&b["number"]) {
                    list.push(b["number"].clone());
                }
            }
        }
    }
    keep_open(&mut cards);
    Ok(json!({ "issues": cards, "partial": partial }))
}

fn saved(data_dir: &Path) -> Map<String, Value> {
    std::fs::read_to_string(data_dir.join(FILE))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

/// The issues and the user's arrangement of them.
pub async fn state(data_dir: &Path, folder: &Path, refresh: bool) -> Value {
    let Some((owner, repo)) = github::repo_of(folder).await else {
        return json!({ "error": "Cette session n'est pas dans un dépôt GitHub." });
    };
    let key = format!("{owner}/{repo}").to_lowercase();
    let hit = CACHED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .and_then(|m| m.get(&key).cloned())
        .filter(|(at, _)| !refresh && at.elapsed() < CACHE);
    let mut out = match hit {
        Some((_, v)) => v,
        None => match fetch(&owner, &repo).await {
            Ok(v) => {
                CACHED
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get_or_insert_with(HashMap::new)
                    .insert(key.clone(), (Instant::now(), v.clone()));
                v
            }
            Err(e) => return json!({ "error": e }),
        },
    };
    let all = saved(data_dir);
    out["repo"] = json!(format!("{owner}/{repo}"));
    out["cards"] = all
        .get(&key)
        .map_or_else(|| json!({}), |a| a["cards"].clone());
    out["links"] = all
        .get(&key)
        .map_or_else(|| json!([]), |a| a["links"].clone());
    out
}

/// Only numbers are kept: `cards` = number -> [column, row], `links` = [blocker, blocked].
fn arrangement(body: &Value) -> Value {
    let pair = |v: &Value| Some([v.get(0)?.as_u64()?, v.get(1)?.as_u64()?]);
    let cards: Map<String, Value> = body["cards"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(k, _)| k.parse::<u64>().is_ok())
        .filter_map(|(k, v)| Some((k.clone(), json!(pair(v)?))))
        .take(MAX_CARDS)
        .collect();
    let links: Vec<[u64; 2]> = body["links"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(pair)
        .filter(|[a, b]| a != b)
        .take(MAX_CARDS)
        .collect();
    json!({ "cards": cards, "links": links })
}

pub async fn save(data_dir: &Path, folder: &Path, body: &Value) -> Result<(), &'static str> {
    let (owner, repo) = github::repo_of(folder)
        .await
        .ok_or("Cette session n'est pas dans un dépôt GitHub.")?;
    let mut all = saved(data_dir);
    all.insert(format!("{owner}/{repo}").to_lowercase(), arrangement(body));
    let text = serde_json::to_string_pretty(&all).unwrap_or_default();
    let tmp = data_dir.join(format!("{FILE}.tmp"));
    std::fs::write(&tmp, text)
        .and_then(|()| std::fs::rename(&tmp, data_dir.join(FILE)))
        .map_err(|_| "Impossible d'enregistrer la frise.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_blockers_of_a_body() {
        let body =
            "**Bloqué par** : #3, #4 et #5\nBlocked by #6\nDépend de #7 ; voir #8, other/repo#9";
        let got: Vec<u64> = blockers_in(body).into_iter().collect();
        assert_eq!(got, [3, 4, 5, 6, 7]);
    }

    #[test]
    fn keeps_open_blockers_and_numbers_only() {
        let mut cards = vec![
            card(
                &json!({ "number": 1, "body": "Blocked by #1, #2, #99" }),
                "o",
                "r",
            )
            .unwrap(),
            card(&json!({ "number": 2 }), "o", "r").unwrap(),
        ];
        keep_open(&mut cards);
        assert_eq!(cards[0]["blockedBy"], json!([2]));
        let got = arrangement(
            &json!({ "cards": { "1": [0, 1], "x": [0, 0] }, "links": [[1, 1], [2, 1]] }),
        );
        assert_eq!(got, json!({ "cards": { "1": [0, 1] }, "links": [[2, 1]] }));
    }
}
