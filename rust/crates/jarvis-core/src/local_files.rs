// Local file tools (local-files.js): the folder allow-list and every path refusal. Only inside the
// folders the user ticked; symbolic links, hidden files, system folders, network paths, MES_CLES.txt
// and Jarvis's own data folder are refused. Listing, searching and moving come later.

use std::path::{Path, PathBuf};

/// Where a "delete" moves the file, inside the same allowed folder.
pub const TRASH: &str = "_A trier";
pub const MAX_LIST: usize = 200;
pub const MAX_RESULTS: usize = 100;
pub const MAX_VISITS: usize = 5000;
pub const MAX_DEPTH: usize = 6;
pub const MAX_READ: usize = 20000;

/// Why an allowed folder was refused, with the sentence shown to the user.
pub const ROOT_ERR: &[(&str, &str)] = &[
    ("chemin", "Chemin refusé : donne un dossier complet de cet ordinateur (pas d'adresse réseau)."),
    ("racine", "Un disque entier ne peut pas être autorisé : choisis un dossier."),
    ("accueil", "Ton dossier personnel entier ne peut pas être autorisé : choisis un dossier dedans (Téléchargements, Documents…)."),
    ("cache", "Les dossiers cachés ne peuvent pas être autorisés."),
    ("systeme", "Les dossiers du système ne peuvent pas être autorisés."),
    ("jarvis", "Le dossier de données de Jarvis ne peut pas être autorisé."),
    ("absent", "Ce dossier n'existe pas."),
];

fn root_error(why: &str) -> String {
    ROOT_ERR
        .iter()
        .find(|(k, _)| *k == why)
        .map(|(_, m)| (*m).to_owned())
        .unwrap_or_default()
}

/// The folder the tools must never touch, wherever it is.
fn blocked_name(name: &str) -> bool {
    let n = name.to_lowercase();
    n == "desktop.ini"
        || n == "thumbs.db"
        || n == "$recycle.bin"
        || n == "system volume information"
        || n == "icon"
        || n == "icon\r"
        || n.starts_with("mes_cles")
}

/// True when the platform compares paths without their case.
pub fn case_insensitive() -> bool {
    cfg!(any(windows, target_os = "macos"))
}

fn lower(p: &str) -> String {
    if case_insensitive() {
        p.to_lowercase()
    } else {
        p.to_owned()
    }
}

/// A lexical absolute path: `.` and `..` folded, no symlink followed (like `path.resolve`).
pub fn lexical_abs(p: &Path) -> PathBuf {
    let base = if p.is_absolute() {
        PathBuf::new()
    } else {
        std::env::current_dir().unwrap_or_default()
    };
    let mut out: Vec<std::ffi::OsString> = Vec::new();
    for comp in base.join(p).components() {
        match comp {
            std::path::Component::RootDir | std::path::Component::Prefix(_) => {
                out.clear();
                out.push(comp.as_os_str().to_os_string());
            }
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                if out.len() > 1 {
                    out.pop();
                }
            }
            std::path::Component::Normal(s) => out.push(s.to_os_string()),
        }
    }
    let mut path = PathBuf::new();
    for part in out {
        path.push(part);
    }
    path
}

/// `child` is `parent` or lives below it, compared lexically like Node's `path.relative`.
pub fn inside(child: &Path, parent: &Path) -> bool {
    let c = lower(&lexical_abs(child).to_string_lossy());
    let p = lower(&lexical_abs(parent).to_string_lossy());
    if c == p {
        return true;
    }
    let with_sep = format!("{p}{}", std::path::MAIN_SEPARATOR);
    c.starts_with(&with_sep)
}

fn segments(p: &str) -> Vec<String> {
    p.split(['/', '\\'])
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Node's `norm()`: lower-case, no accents, only letters, digits, `.` and `*`.
fn norm(t: &str) -> String {
    let lower = t.to_lowercase();
    let stripped: String = lower
        .chars()
        .filter(|c| !('\u{0300}'..='\u{036f}').contains(c))
        .collect();
    let cleaned: String = stripped
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '*' {
                c
            } else {
                ' '
            }
        })
        .collect();
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `~/…` becomes an absolute path under the home folder.
pub fn home_dir() -> Option<PathBuf> {
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(var).map(PathBuf::from)
}

/// System folders: refused as an allowed folder, and anything inside them. The temp folder stays usable.
fn system_dirs() -> Vec<PathBuf> {
    let home = home_dir();
    let list: Vec<PathBuf> = if cfg!(windows) {
        [
            std::env::var("SystemRoot")
                .ok()
                .unwrap_or_else(|| "C:\\Windows".to_owned()),
            std::env::var("ProgramFiles").unwrap_or_default(),
            std::env::var("ProgramFiles(x86)").unwrap_or_default(),
            std::env::var("ProgramData").unwrap_or_default(),
            std::env::var("LOCALAPPDATA").unwrap_or_default(),
            std::env::var("APPDATA").unwrap_or_default(),
        ]
        .into_iter()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .chain(home.clone().map(|h| h.join("AppData")))
        .collect()
    } else if cfg!(target_os = "macos") {
        [
            "/System",
            "/Library",
            "/Applications",
            "/usr",
            "/bin",
            "/sbin",
            "/etc",
            "/private",
            "/var",
            "/opt",
            "/cores",
        ]
        .iter()
        .map(PathBuf::from)
        .chain(home.clone().map(|h| h.join("Library")))
        .collect()
    } else {
        [
            "/etc", "/usr", "/bin", "/sbin", "/lib", "/lib32", "/lib64", "/var", "/boot", "/proc",
            "/sys", "/dev", "/run", "/opt", "/root", "/snap", "/srv",
        ]
        .iter()
        .map(PathBuf::from)
        .collect()
    };
    list
}

fn real(p: &Path) -> Option<PathBuf> {
    std::fs::canonicalize(p).ok()
}

/// True when the path is a system folder or lives inside one; the temp folder is never one.
pub fn is_system(p: &Path) -> bool {
    let tmp = std::env::temp_dir();
    let tmp_real = real(&tmp).unwrap_or(tmp.clone());
    let r = real(p).unwrap_or_else(|| p.to_path_buf());
    if inside(&r, &tmp_real) || inside(p, &tmp) {
        return false;
    }
    system_dirs().iter().any(|d| {
        let dr = real(d).unwrap_or_else(|| d.clone());
        inside(p, d) || inside(&r, &dr) || inside(d, p) || inside(&dr, &r)
    })
}

/// True when the path lives in Jarvis's own data folder.
pub fn in_data(p: &Path, data_dir: &Path) -> bool {
    if data_dir.as_os_str().is_empty() {
        return false;
    }
    let d = real(data_dir).unwrap_or_else(|| data_dir.to_path_buf());
    let r = real(p).unwrap_or_else(|| p.to_path_buf());
    inside(p, data_dir) || inside(&r, &d)
}

/// Network paths, control characters and Windows drive-relative paths.
pub fn unsafe_input(p: &str) -> bool {
    if p.is_empty() {
        return true;
    }
    if p.chars().any(|c| (c as u32) <= 0x1f) {
        return true;
    }
    if p.starts_with("\\\\") || p.starts_with("//") {
        return true;
    }
    let bytes: Vec<char> = p.chars().collect();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == ':' {
        let third = bytes.get(2);
        if third.is_some_and(|c| *c != '\\' && *c != '/') {
            return true;
        }
        // A second colon anywhere after the drive letter (Windows alternate data stream).
        if cfg!(windows) && p[2..].contains(':') {
            return true;
        }
    }
    false
}

/// Why a folder cannot be an allowed root, or `""`.
pub fn root_problem(p: &str, data_dir: &Path) -> String {
    if unsafe_input(p) || !Path::new(p).is_absolute() {
        return "chemin".to_owned();
    }
    let r = PathBuf::from(p);
    if r.parent().is_none() {
        return "racine".to_owned();
    }
    let home = home_dir();
    if let Some(home) = &home {
        if inside(home, &r)
            || (real(&r).is_some() && real(home).is_some_and(|hr| inside(&hr, &real(&r).unwrap())))
        {
            return "accueil".to_owned();
        }
    }
    let text = r.to_string_lossy().to_string();
    if segments(&text)
        .iter()
        .any(|s| s.starts_with('.') || blocked_name(s))
    {
        return "cache".to_owned();
    }
    if is_system(&r) {
        return "systeme".to_owned();
    }
    if in_data(&r, data_dir)
        || (!data_dir.as_os_str().is_empty()
            && (inside(data_dir, &r)
                || inside(
                    &real(data_dir).unwrap_or_else(|| data_dir.to_path_buf()),
                    &real(&r).unwrap_or_else(|| r.clone()),
                )))
    {
        return "jarvis".to_owned();
    }
    String::new()
}

/// Cleans the list saved in actions.json. Returns `(roots, error)`.
pub fn clean_roots(list: &[String], data_dir: &Path) -> (Vec<PathBuf>, String) {
    let mut roots: Vec<PathBuf> = Vec::new();
    let mut error = String::new();
    for f in list {
        let p = f
            .trim()
            .trim_matches(['"', '\''])
            .chars()
            .take(400)
            .collect::<String>();
        if p.is_empty() {
            continue;
        }
        let mut why = root_problem(&p, data_dir);
        if why.is_empty() && !std::fs::metadata(&p).map(|m| m.is_dir()).unwrap_or(false) {
            why = "absent".to_owned();
        }
        if !why.is_empty() {
            error = root_error(&why);
            continue;
        }
        let r = PathBuf::from(&p);
        if !roots
            .iter()
            .any(|x| lower(&x.to_string_lossy()) == lower(&r.to_string_lossy()))
        {
            roots.push(r);
        }
    }
    roots.truncate(20);
    (roots, error)
}

/// Roots usable right now: still present and still acceptable.
pub fn live_roots(roots: &[PathBuf], data_dir: &Path) -> Vec<PathBuf> {
    roots
        .iter()
        .filter(|r| root_problem(&r.to_string_lossy(), data_dir).is_empty() && real(r).is_some())
        .cloned()
        .collect()
}

/// A checked path, inside one of the allowed folders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    pub path: PathBuf,
    pub root: PathBuf,
}

/// Turns what the model wrote into a checked path.
pub fn check(
    input: &str,
    roots: &[PathBuf],
    data_dir: &Path,
    base: Option<&Path>,
) -> Result<Checked, String> {
    let roots = live_roots(roots, data_dir);
    if roots.is_empty() {
        return Err(
            "Aucun dossier de fichiers autorisé : coche-en dans Réglages > Contrôle de l'ordinateur."
                .to_owned(),
        );
    }
    let mut p = input
        .trim()
        .trim_matches(['"', '\''])
        .chars()
        .take(500)
        .collect::<String>();
    if p.is_empty() {
        if let Some(b) = base {
            p = b.to_string_lossy().into_owned();
        }
    }
    if p.is_empty() {
        return Err("Il manque le fichier ou le dossier.".to_owned());
    }
    if unsafe_input(&p) {
        return Err("Chemin refusé (adresse réseau ou caractères interdits).".to_owned());
    }
    if p == "~" || p.starts_with("~/") || p.starts_with("~\\") {
        let Some(home) = home_dir() else {
            return Err("Chemin refusé (adresse réseau ou caractères interdits).".to_owned());
        };
        p = home
            .join(p[1..].trim_start_matches(['/', '\\']))
            .to_string_lossy()
            .into_owned();
    }
    let abs = if Path::new(&p).is_absolute() {
        PathBuf::from(&p)
    } else {
        let parts = segments(&p);
        let first = parts.first().cloned().unwrap_or_default();
        let by_name = roots
            .iter()
            .find(|r| {
                r.file_name()
                    .map(|n| norm(&n.to_string_lossy()) == norm(&first))
                    .unwrap_or(false)
            })
            .cloned();
        match by_name {
            Some(root) => {
                let mut out = root;
                for s in &parts[1..] {
                    out.push(s);
                }
                out
            }
            None => match base {
                Some(b) => b.join(&p),
                None => {
                    let existing = roots
                        .iter()
                        .find(|r| r.join(&p).exists())
                        .cloned()
                        .unwrap_or_else(|| roots[0].clone());
                    existing.join(&p)
                }
            },
        }
    };
    let mut sorted = roots.clone();
    sorted.sort_by_key(|r| std::cmp::Reverse(r.to_string_lossy().len()));
    let Some(root) = sorted.into_iter().find(|r| inside(&abs, r)) else {
        let shown: String = input.trim().chars().take(80).collect();
        return Err(format!(
            "« {shown} » n'est pas dans tes dossiers de fichiers autorisés."
        ));
    };
    let rel = abs.strip_prefix(&root).unwrap_or(Path::new(""));
    let parts = segments(&rel.to_string_lossy());
    if parts
        .iter()
        .any(|s| s == ".." || s.starts_with('.') || blocked_name(s))
    {
        return Err("Fichier caché ou protégé : Jarvis n'y touche pas.".to_owned());
    }
    // No symbolic link (nor Windows junction) anywhere below the root.
    let mut cur = root.clone();
    for s in &parts {
        cur.push(s);
        match std::fs::symlink_metadata(&cur) {
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err(
                    "Lien symbolique refusé : Jarvis ne suit pas les raccourcis de dossiers."
                        .to_owned(),
                )
            }
            Ok(_) => {}
            Err(_) => break,
        }
    }
    // Then realpath must agree.
    let mut probe = abs.clone();
    loop {
        if probe.exists() {
            break;
        }
        match probe.parent() {
            Some(parent) if parent != probe => probe = parent.to_path_buf(),
            _ => break,
        }
    }
    let rp = real(&probe);
    let rr = real(&root);
    match (rp, rr) {
        (Some(rp), Some(rr)) if inside(&rp, &rr) => {}
        _ => {
            let shown: String = input.trim().chars().take(80).collect();
            return Err(format!(
                "« {shown} » sort de tes dossiers de fichiers autorisés."
            ));
        }
    }
    if in_data(&abs, data_dir) || is_system(&abs) {
        return Err("Dossier protégé : Jarvis n'y touche pas.".to_owned());
    }
    Ok(Checked { path: abs, root })
}

/// `Téléchargements/facture.pdf` style label shown to the user.
pub fn label(p: &Path, root: &Path) -> String {
    let name = root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    match p.strip_prefix(root) {
        Ok(rel) if !rel.as_os_str().is_empty() => {
            let rel = rel.to_string_lossy().replace('\\', "/");
            format!("{name}/{rel}")
        }
        _ => name,
    }
}

/// The names the file tools never touch, exported for the callers that need it.
pub fn is_blocked_name(name: &str) -> bool {
    name.starts_with('.') || blocked_name(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_root(name: &str) -> PathBuf {
        let d =
            std::env::temp_dir().join(format!("jarvis-localfiles-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn empty_data() -> PathBuf {
        std::env::temp_dir().join("jarvis-localfiles-no-data")
    }

    #[test]
    fn refuses_network_and_odd_paths() {
        assert!(unsafe_input(""));
        assert!(unsafe_input("\\\\server\\share"));
        assert!(unsafe_input("//server/share"));
        assert!(unsafe_input("C:relative"));
        assert!(unsafe_input("a\u{0000}b"));
        assert!(!unsafe_input("C:\\Users\\moi"));
        assert!(!unsafe_input("/home/moi"));
    }

    #[test]
    fn refuses_a_whole_disk_and_the_home_folder() {
        let data = empty_data();
        let root = if cfg!(windows) { "C:\\" } else { "/" };
        assert_eq!(root_problem(root, &data), "racine");
        if let Some(home) = home_dir() {
            assert_eq!(root_problem(&home.to_string_lossy(), &data), "accueil");
        }
    }

    #[test]
    fn refuses_hidden_names_and_jarvis_data() {
        let data = tmp_root("data");
        let inside = data.join("fichiers");
        std::fs::create_dir_all(&inside).unwrap();
        assert_eq!(root_problem(&inside.to_string_lossy(), &data), "jarvis");
        let cache = tmp_root("cache").join(".cache");
        std::fs::create_dir_all(&cache).unwrap();
        assert_eq!(root_problem(&cache.to_string_lossy(), &data), "cache");
        let keys = tmp_root("keys");
        std::fs::write(keys.join("MES_CLES.txt"), "x").unwrap();
        assert!(is_blocked_name("MES_CLES.txt"));
        assert!(is_blocked_name(".bashrc"));
        assert!(!is_blocked_name("facture.pdf"));
    }

    #[test]
    fn cleans_and_keeps_only_the_good_roots() {
        let data = tmp_root("clean");
        let good = tmp_root("good");
        let list = vec![
            good.to_string_lossy().into_owned(),
            good.to_string_lossy().into_owned(),
            "/".to_owned(),
            data.to_string_lossy().into_owned(),
            "".to_owned(),
        ];
        let (roots, error) = clean_roots(&list, &data);
        assert_eq!(roots.len(), 1);
        assert_eq!(roots[0], good);
        assert!(!error.is_empty());
    }

    #[test]
    fn checks_a_path_inside_an_allowed_folder() {
        let data = tmp_root("check-data");
        let root = tmp_root("check-root");
        std::fs::create_dir_all(root.join("sous")).unwrap();
        std::fs::write(root.join("sous").join("note.txt"), "bonjour").unwrap();
        let roots = vec![root.clone()];

        let ok = check("note.txt", &roots, &data, Some(&root.join("sous"))).unwrap();
        assert_eq!(ok.path, root.join("sous").join("note.txt"));

        let abs = check(
            &root.join("sous").join("note.txt").to_string_lossy(),
            &roots,
            &data,
            None,
        )
        .unwrap();
        assert_eq!(abs.root, root);

        assert!(check("../secret", &roots, &data, None).is_err());
        assert!(check(".cache", &roots, &data, None).is_err());
        assert!(check("//server/share", &roots, &data, None).is_err());
        assert!(check("", &roots, &data, None).is_err());
        assert!(check("note.txt", &[], &data, None).is_err());
    }

    #[test]
    fn refuses_a_symlink_below_the_root() {
        #[cfg(unix)]
        {
            let data = tmp_root("link-data");
            let root = tmp_root("link-root");
            let outside = tmp_root("link-outside");
            std::fs::write(outside.join("secret.txt"), "x").unwrap();
            std::os::unix::fs::symlink(outside.join("secret.txt"), root.join("raccourci")).unwrap();
            let roots = vec![root.clone()];
            let err = check("raccourci", &roots, &data, None).unwrap_err();
            assert!(err.contains("Lien symbolique"), "{err}");
        }
    }

    #[test]
    fn labels_a_path_like_the_page_does() {
        let root = PathBuf::from("/tmp/Downloads");
        assert_eq!(
            label(&root.join("a").join("b.pdf"), &root),
            "Downloads/a/b.pdf"
        );
        assert_eq!(label(&root, &root), "Downloads");
    }
}
