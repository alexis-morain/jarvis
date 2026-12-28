//! The PATH of an app opened from the Dock or the Finder. macOS gives it only the system folders, not what the
//! shell adds: `claude`, `codex`, `npx`… installed by Homebrew or npm looked missing.

use std::path::Path;

const SYSTEM: &str = "/usr/bin:/bin:/usr/sbin:/sbin";

/// Same folders on every Mac: Homebrew (Apple Silicon, then Intel, also npm's default).
const SHARED: [&str; 2] = ["/opt/homebrew/bin", "/usr/local/bin"];

/// Under the home folder: Claude Code's own installers, then npm's usual prefix, Bun and Volta.
const IN_HOME: [&str; 5] = [
    ".local/bin",
    ".claude/local",
    ".npm-global/bin",
    ".bun/bin",
    ".volta/bin",
];

/// nvm keeps one folder per version of Node: the newest first.
fn nvm_dirs(home: &str) -> Vec<String> {
    let root = Path::new(home).join(".nvm/versions/node");
    let mut found: Vec<(Vec<u32>, String)> = std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let version = name
                .strip_prefix('v')?
                .split('.')
                .map(|n| n.parse().ok())
                .collect::<Option<Vec<u32>>>()?;
            let dir = e.path().join("bin");
            dir.is_dir()
                .then(|| (version, dir.to_string_lossy().into_owned()))
        })
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0));
    found.into_iter().map(|(_, dir)| dir).collect()
}

/// `path` followed by the usual install folders it lacks. What it already finds stays first. The fixed folders are
/// added even when absent: a CLI installed while the app runs is then found without a restart.
fn completed(path: &str, home: &str) -> String {
    let path = if path.is_empty() { SYSTEM } else { path };
    let mut dirs: Vec<String> = path.split(':').map(str::to_owned).collect();
    let mut usual: Vec<String> = SHARED.iter().map(|d| (*d).to_owned()).collect();
    if !home.is_empty() {
        usual.extend(IN_HOME.iter().map(|d| format!("{home}/{d}")));
        usual.extend(nvm_dirs(home));
    }
    for dir in usual {
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    dirs.join(":")
}

/// Completes the PATH of this process, so of everything it starts. Call it before any thread.
pub fn complete() {
    let var = |name| std::env::var(name).unwrap_or_default();
    std::env::set_var("PATH", completed(&var("PATH"), &var("HOME")));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dock_path_gets_the_install_folders() {
        assert_eq!(
            completed(SYSTEM, "/Users/lea"),
            "/usr/bin:/bin:/usr/sbin:/sbin:/opt/homebrew/bin:/usr/local/bin:/Users/lea/.local/bin:\
             /Users/lea/.claude/local:/Users/lea/.npm-global/bin:/Users/lea/.bun/bin:/Users/lea/.volta/bin"
        );
    }

    #[test]
    fn a_shell_path_keeps_its_order_without_repeats() {
        let shell = "/opt/homebrew/bin:/Users/lea/.local/bin:/usr/bin";
        let out = completed(shell, "/Users/lea");
        assert!(out.starts_with(&format!("{shell}:/usr/local/bin:")));
        assert_eq!(out.matches("/opt/homebrew/bin").count(), 1);
        assert_eq!(out.matches("/Users/lea/.local/bin").count(), 1);
        assert_eq!(completed(&out, "/Users/lea"), out);
    }

    #[test]
    fn an_empty_path_keeps_the_system_folders() {
        assert!(completed("", "/Users/lea").starts_with(&format!("{SYSTEM}:/opt/homebrew/bin")));
    }

    #[test]
    fn no_home_adds_no_relative_folder() {
        assert_eq!(
            completed(SYSTEM, ""),
            format!("{SYSTEM}:/opt/homebrew/bin:/usr/local/bin")
        );
    }

    #[cfg(unix)]
    #[test]
    fn nvm_gives_its_newest_node_first() {
        let home = std::env::temp_dir().join(format!("nemos-nvm-{}", std::process::id()));
        let node = home.join(".nvm/versions/node");
        for v in ["v9.11.2", "v22.3.0", "v20.10.0", "system"] {
            std::fs::create_dir_all(node.join(v).join("bin")).unwrap();
        }
        // a version removed halfway has no bin
        std::fs::create_dir_all(node.join("v24.0.0")).unwrap();
        let bin = |v: &str| node.join(v).join("bin").to_string_lossy().into_owned();
        let out = completed(SYSTEM, &home.to_string_lossy());
        let _ = std::fs::remove_dir_all(&home);
        let tail = [bin("v22.3.0"), bin("v20.10.0"), bin("v9.11.2")].join(":");
        assert!(out.ends_with(&format!("/.volta/bin:{tail}")), "{out}");
    }
}
