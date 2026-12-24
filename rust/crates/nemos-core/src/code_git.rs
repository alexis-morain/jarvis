// Git, for the App Code: a session in its own worktree (#713), and what changed since the last request, with
// the way back (#738). The state of the folder is kept as a tree object, written through an index of our own:
// the user's index, branches and stash are never touched. Git drops these objects by itself after two weeks.
// Everything here blocks: call it from a thread that may wait.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{json, Value};

use crate::app_code;

/// An untracked file bigger than this is left out: a copy of it would stay in the repository for days.
const MAX_FILE: u64 = 20 * 1024 * 1024;
const MAX_SKIPPED: usize = 200;
const MAX_FILES: usize = 300;
const MAX_DIFF: usize = 60_000;

pub const NOT_GIT: &str = "Ce dossier n'est pas un dépôt git avec au moins un commit.";
const STALE: &str = "Les fichiers ont changé depuis l'affichage : relis la liste avant d'annuler.";
const LOST: &str = "Git n'a plus l'état d'avant cette demande.";

fn command(dir: &Path) -> Command {
    let mut c = Command::new("git");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    // a repository's own configuration must not get a program run by reading it
    c.arg("-C").arg(dir).args(["-c", "core.fsmonitor=false"]);
    c.args(["-c", "core.quotepath=false"]);
    c.env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0");
    c
}

fn run(mut c: Command, input: &[u8]) -> Result<Vec<u8>, String> {
    let mut child = c
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "Git n'est pas installé.".to_owned())?;
    if let Some(mut i) = child.stdin.take() {
        let _ = i.write_all(input);
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if out.status.success() {
        return Ok(out.stdout);
    }
    let text = String::from_utf8_lossy(&out.stderr).trim().to_owned();
    Err(crate::js::truncate_chars(&text, 300))
}

fn git(dir: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let mut c = command(dir);
    c.args(args);
    run(c, b"")
}

fn line(dir: &Path, args: &[&str]) -> Option<String> {
    let out = git(dir, args).ok()?;
    let text = String::from_utf8_lossy(&out).trim().to_owned();
    (!text.is_empty()).then_some(text)
}

fn names(out: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(out)
        .split('\0')
        .filter(|x| !x.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The top folder of a repository that has a commit.
pub fn root_of(folder: &Path) -> Option<PathBuf> {
    line(folder, &["rev-parse", "--verify", "--quiet", "HEAD"])?;
    line(folder, &["rev-parse", "--show-toplevel"]).map(PathBuf::from)
}

/// A tree id, as it is kept in the settings: never anything git could read as an option or a branch.
pub fn valid_tree(id: &str) -> bool {
    (40..=64).contains(&id.len()) && id.chars().all(|c| c.is_ascii_hexdigit())
}

// ---- what changed since a request ----

/// The files as they are now, tracked or not, but for the ignored ones.
pub fn snapshot(root: &Path) -> Result<String, String> {
    let dir = tempdir()?;
    let index = dir.join("index");
    let done = write_tree(root, &index);
    let _ = std::fs::remove_dir_all(&dir);
    done
}

fn tempdir() -> Result<PathBuf, String> {
    let dir = std::env::temp_dir().join(format!("nemos-git-{}", app_code::new_id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

fn write_tree(root: &Path, index: &Path) -> Result<String, String> {
    // from a copy of the user's index, git only reads again the files that changed
    if let Some(own) = line(root, &["rev-parse", "--git-path", "index"]) {
        let _ = std::fs::copy(root.join(own), index);
    }
    let untracked = names(&git(
        root,
        &["ls-files", "--others", "--exclude-standard", "-z"],
    )?);
    let big: Vec<String> = untracked
        .into_iter()
        .filter(|f| std::fs::metadata(root.join(f)).is_ok_and(|m| m.len() > MAX_FILE))
        .map(|f| format!(":(exclude,literal){f}"))
        .collect();
    if big.len() > MAX_SKIPPED {
        return Err("Trop de gros fichiers dans ce dossier.".to_owned());
    }
    let mut add = command(root);
    add.env("GIT_INDEX_FILE", index)
        .args(["add", "-A", "--", "."])
        .args(&big);
    run(add, b"")?;
    let mut write = command(root);
    write.env("GIT_INDEX_FILE", index).arg("write-tree");
    let tree = String::from_utf8_lossy(&run(write, b"")?).trim().to_owned();
    valid_tree(&tree).then_some(tree).ok_or(LOST.to_owned())
}

/// The letter of git (A, M, D, T) and the path of each file that differs between two trees.
fn between(root: &Path, from: &str, to: &str) -> Result<Vec<(char, String)>, String> {
    if !valid_tree(from) || !valid_tree(to) {
        return Err(LOST.to_owned());
    }
    let out = git(
        root,
        &[
            "diff",
            "--name-status",
            "--no-renames",
            "--no-ext-diff",
            "--ignore-submodules=all",
            "-z",
            from,
            to,
        ],
    )
    .map_err(|_| LOST.to_owned())?;
    let parts = names(&out);
    Ok(parts
        .as_chunks::<2>()
        .0
        .iter()
        .map(|[s, f]| (s.chars().next().unwrap_or('M'), f.clone()))
        .collect())
}

/// The files changed since `tree`. `now` names what was looked at: an undo is only accepted for it.
pub fn changes(folder: &Path, tree: &str) -> Result<Value, String> {
    let root = root_of(folder).ok_or(NOT_GIT)?;
    let now = snapshot(&root)?;
    let files = between(&root, tree, &now)?;
    let shown: Vec<Value> = files
        .iter()
        .take(MAX_FILES)
        .map(|(s, f)| json!({ "path": f, "status": s.to_string() }))
        .collect();
    Ok(json!({ "now": now, "count": files.len(), "files": shown }))
}

/// The diff of one of these files.
pub fn diff(folder: &Path, tree: &str, now: &str, file: &str) -> Result<String, String> {
    let root = root_of(folder).ok_or(NOT_GIT)?;
    if !between(&root, tree, now)?.iter().any(|(_, f)| f == file) {
        return Err("Élément introuvable : actualise la liste.".to_owned());
    }
    let mut c = command(&root);
    c.env("GIT_LITERAL_PATHSPECS", "1").args([
        "diff",
        "--no-color",
        "--no-ext-diff",
        "--no-textconv",
        tree,
        now,
        "--",
        file,
    ]);
    let out = run(c, b"")?;
    let text = String::from_utf8_lossy(&out);
    let mut cut: String = text.chars().take(MAX_DIFF).collect();
    if cut.len() < text.len() {
        cut.push_str("\n…");
    }
    Ok(cut)
}

/// Puts the files back as they were in `tree`, if they are still as shown (`now`). Returns the state just
/// left, which brings everything back when it is given as `tree`.
pub fn go_back(folder: &Path, tree: &str, now: &str) -> Result<String, String> {
    let root = root_of(folder).ok_or(NOT_GIT)?;
    let current = snapshot(&root)?;
    if current != now {
        return Err(STALE.to_owned());
    }
    let files = between(&root, tree, &current)?;
    let back: Vec<u8> = files
        .iter()
        .filter(|(s, _)| *s != 'A')
        .flat_map(|(_, f)| [f.as_bytes(), b"\0"].concat())
        .collect();
    // first what git may refuse: nothing is deleted if it does
    if !back.is_empty() {
        let mut c = command(&root);
        c.env("GIT_LITERAL_PATHSPECS", "1")
            .args(["restore", "--worktree", "--source", tree])
            .args(["--pathspec-from-file=-", "--pathspec-file-nul"]);
        run(c, &back)?;
    }
    for (_, f) in files.iter().filter(|(s, _)| *s == 'A') {
        let path = root.join(f);
        std::fs::remove_file(&path).map_err(|e| format!("{f} : {e}"))?;
        // the folders made for it go too, as long as they are empty
        for dir in path.ancestors().skip(1).take_while(|d| *d != root) {
            if std::fs::remove_dir(dir).is_err() {
                break;
            }
        }
    }
    Ok(current)
}

// ---- a session in its own worktree ----

fn slug(title: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    let plain: String = title
        .to_lowercase()
        .nfd()
        .filter(|c| !('\u{0300}'..='\u{036f}').contains(c))
        .map(|c| if c.is_ascii_alphanumeric() { c } else { ' ' })
        .collect();
    let mut out = String::new();
    for w in plain.split_whitespace() {
        if out.len() + w.len() > 32 {
            break;
        }
        out += w;
        out.push('-');
    }
    let id: String = app_code::new_id()
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect();
    out + &id[id.len().saturating_sub(5)..]
}

pub struct Worktree {
    /// Its top folder.
    pub root: PathBuf,
    /// Where the session works: the same subfolder as the one chosen.
    pub folder: PathBuf,
    pub branch: String,
}

/// A copy of the repository on its own new branch, from the last commit, in a folder next to it.
pub fn add_worktree(folder: &Path, title: &str) -> Result<Worktree, String> {
    let top = root_of(folder).ok_or(NOT_GIT)?;
    let inside = line(folder, &["rev-parse", "--show-prefix"]).unwrap_or_default();
    let name = top
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or(NOT_GIT)?;
    let slug = slug(title);
    // git writes `/` on Windows too: rebuilt from its parts, the path has one kind of separator
    let root: PathBuf = top
        .with_file_name(format!("{name}-worktrees"))
        .join(&slug)
        .components()
        .collect();
    let branch = format!("nemos/{slug}");
    let path = root.to_string_lossy().into_owned();
    git(&top, &["worktree", "add", "-q", "-b", &branch, &path])
        .map_err(|e| format!("Git n'a pas pu créer la copie séparée : {e}"))?;
    let chosen: PathBuf = root.join(inside).components().collect();
    Ok(Worktree {
        folder: if chosen.is_dir() {
            chosen
        } else {
            root.clone()
        },
        root,
        branch,
    })
}

/// Removes the copy of a session. Git itself refuses while it holds a change that is not committed; the
/// branch stays, with its commits.
pub fn remove_worktree(root: &Path) -> Result<(), String> {
    if !root.exists() {
        return Ok(());
    }
    // `.git` is a file in a worktree and a folder in a repository: never the repository itself
    let common = line(
        root,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )
    .filter(|_| root.join(".git").is_file())
    .ok_or("Ce dossier n'est pas une copie séparée.")?;
    let path = root.to_string_lossy().into_owned();
    git(Path::new(&common), &["worktree", "remove", &path]).map_err(|e| {
        format!("La copie séparée est gardée, sans doute à cause de changements non commités : {e}")
    })?;
    if let Some(parent) = root.parent() {
        let _ = std::fs::remove_dir(parent); // only when it is empty
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("projet");
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("a.txt"), "un\n").unwrap();
        std::fs::write(root.join("src").join("b.txt"), "deux\n").unwrap();
        std::fs::write(root.join(".gitignore"), "ignore.txt\n").unwrap();
        for args in [
            &["init", "-q"][..],
            &["config", "user.email", "test@example.com"],
            &["config", "user.name", "Test"],
            &["config", "commit.gpgsign", "false"],
            &["config", "core.autocrlf", "false"],
            &["add", "-A"],
            &["commit", "-q", "-m", "debut"],
        ] {
            git(&root, args).unwrap();
        }
        (dir, root)
    }

    fn read(root: &Path, f: &str) -> String {
        std::fs::read_to_string(root.join(f)).unwrap_or_default()
    }

    #[test]
    fn undoes_a_request_and_the_undo() {
        let (_dir, root) = repo();
        // changes of the user from before the request: they must survive
        std::fs::write(root.join("a.txt"), "un modifié\n").unwrap();
        std::fs::write(root.join("brouillon.txt"), "à moi\n").unwrap();
        git(&root, &["add", "a.txt"]).unwrap();
        let status = git(&root, &["status", "--porcelain"]).unwrap();
        let before = snapshot(&root).unwrap();
        assert_eq!(git(&root, &["status", "--porcelain"]).unwrap(), status);

        std::fs::write(root.join("a.txt"), "écrasé\n").unwrap();
        std::fs::remove_file(root.join("src").join("b.txt")).unwrap();
        std::fs::create_dir_all(root.join("neuf")).unwrap();
        std::fs::write(root.join("neuf").join("[c].txt"), "neuf\n").unwrap();
        std::fs::write(root.join("ignore.txt"), "x").unwrap();
        let seen = changes(&root.join("neuf"), &before).unwrap();
        assert_eq!(seen["count"], 3, "{seen}");
        let now = seen["now"].as_str().unwrap();
        let text = diff(&root, &before, now, "a.txt").unwrap();
        assert!(text.contains("-un modifié") && text.contains("+écrasé"));
        assert!(diff(&root, &before, now, "brouillon.txt").is_err());

        let left = go_back(&root, &before, now).unwrap();
        assert_eq!(read(&root, "a.txt"), "un modifié\n");
        assert_eq!(read(&root, "src/b.txt"), "deux\n");
        assert_eq!(read(&root, "brouillon.txt"), "à moi\n");
        assert_eq!(read(&root, "ignore.txt"), "x");
        assert!(!root.join("neuf").exists());

        go_back(&root, &left, &before).unwrap();
        assert_eq!(read(&root, "a.txt"), "écrasé\n");
        assert_eq!(read(&root, "neuf/[c].txt"), "neuf\n");
        assert!(!root.join("src").join("b.txt").exists());
    }

    #[test]
    fn refuses_to_undo_what_was_not_shown() {
        let (_dir, root) = repo();
        let before = snapshot(&root).unwrap();
        std::fs::write(root.join("a.txt"), "x\n").unwrap();
        let now = snapshot(&root).unwrap();
        std::fs::write(root.join("a.txt"), "y\n").unwrap();
        assert_eq!(go_back(&root, &before, &now).unwrap_err(), STALE);
        assert_eq!(read(&root, "a.txt"), "y\n");
        assert_eq!(changes(&root, "--output=x").unwrap_err(), LOST);
    }

    #[test]
    fn makes_a_worktree_and_keeps_one_with_changes() {
        let (dir, root) = repo();
        let w = add_worktree(&root.join("src"), "Corriger l'été, vite !").unwrap();
        assert!(
            w.branch.starts_with("nemos/corriger-l-ete-vite-"),
            "{}",
            w.branch
        );
        assert!(w.folder.ends_with("src") && w.folder.join("b.txt").is_file());
        std::fs::write(w.root.join("neuf.txt"), "x").unwrap();
        assert!(remove_worktree(&w.root).is_err());
        assert!(w.root.join("neuf.txt").is_file());
        std::fs::remove_file(w.root.join("neuf.txt")).unwrap();
        remove_worktree(&w.root).unwrap();
        assert!(!w.root.exists() && !dir.path().join("projet-worktrees").exists());
        assert!(line(&root, &["rev-parse", "--verify", &w.branch]).is_some());
        assert!(remove_worktree(&root).is_err());
        assert!(add_worktree(dir.path(), "x").is_err());
    }
}
