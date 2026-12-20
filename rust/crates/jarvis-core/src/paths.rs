use std::env;
use std::path::{Path, PathBuf};

pub const DEFAULT_PORT: u16 = 47821;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JarvisPaths {
    pub port: u16,
    pub data_dir: PathBuf,
    pub public_dir: PathBuf,
}

impl JarvisPaths {
    pub fn new(port: u16, data_dir: impl Into<PathBuf>, public_dir: impl Into<PathBuf>) -> Self {
        Self {
            port,
            data_dir: data_dir.into(),
            public_dir: public_dir.into(),
        }
    }

    pub fn from_env() -> Self {
        let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let exe_dir = env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| cwd.clone());
        Self::resolve(|name| env::var(name).ok(), &cwd, &exe_dir)
    }

    pub fn resolve(get_env: impl Fn(&str) -> Option<String>, cwd: &Path, exe_dir: &Path) -> Self {
        let port = get_env("JARVIS_PORT")
            .and_then(|v| v.parse::<u16>().ok())
            .filter(|p| *p > 0)
            .unwrap_or(DEFAULT_PORT);

        let cwd_public = cwd.join("public");
        let exe_public = exe_dir.join("public");
        let dev_root = cwd_public.is_dir();
        let app_root = if dev_root { cwd } else { exe_dir };

        let data_dir = get_env("JARVIS_DATA")
            .filter(|v| !v.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| app_root.to_path_buf());

        let public_dir = get_env("JARVIS_PUBLIC")
            .filter(|v| !v.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                if dev_root {
                    cwd_public
                } else if exe_public.is_dir() {
                    exe_public
                } else {
                    app_root.to_path_buf()
                }
            });

        Self {
            port,
            data_dir,
            public_dir,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn port_defaults_and_rejects_invalid_values() {
        let cwd = Path::new("/tmp/jarvis");
        for value in [
            None,
            Some("".to_owned()),
            Some("0".to_owned()),
            Some("abc".to_owned()),
            Some("70000".to_owned()),
        ] {
            let paths = JarvisPaths::resolve(
                |name| (name == "JARVIS_PORT").then(|| value.clone()).flatten(),
                cwd,
                cwd,
            );
            assert_eq!(paths.port, DEFAULT_PORT);
        }
        let paths = JarvisPaths::resolve(
            |name| {
                (name == "JARVIS_PORT")
                    .then(|| Some("5000".to_owned()))
                    .flatten()
            },
            cwd,
            cwd,
        );
        assert_eq!(paths.port, 5000);
    }

    #[test]
    fn explicit_data_and_public_dirs_win() {
        let cwd = Path::new("/tmp/jarvis");
        let paths = JarvisPaths::resolve(
            |name| match name {
                "JARVIS_DATA" => Some("/data".to_owned()),
                "JARVIS_PUBLIC" => Some("/public".to_owned()),
                _ => None,
            },
            cwd,
            cwd,
        );
        assert_eq!(paths.data_dir, PathBuf::from("/data"));
        assert_eq!(paths.public_dir, PathBuf::from("/public"));
    }

    #[test]
    fn falls_back_to_app_root_without_public() {
        let dir = tempfile::tempdir().unwrap();
        let paths = JarvisPaths::resolve(|_| None, dir.path(), dir.path());
        assert_eq!(paths.data_dir, dir.path());
        assert_eq!(paths.public_dir, dir.path());
    }
}
