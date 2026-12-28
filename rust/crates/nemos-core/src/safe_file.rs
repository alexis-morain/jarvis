use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde_json::Value;

pub const NOT_SAVED: &str = "Impossible d'enregistrer.";

/// What a data file holds. A file that is there but can't be read (rights, disk) is an `Err`:
/// nothing says it is damaged, so nothing may be written over it.
pub enum Found {
    Missing,
    Good(Value),
    Damaged,
}

impl Found {
    pub fn value(self) -> Option<Value> {
        match self {
            Found::Good(v) => Some(v),
            _ => None,
        }
    }
}

/// An empty file holds nothing to lose: it counts as missing.
fn parse(bytes: &[u8], shape: fn(&Value) -> bool) -> Found {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Found::Missing;
    }
    match serde_json::from_slice(bytes) {
        Ok(v) if shape(&v) => Found::Good(v),
        _ => Found::Damaged,
    }
}

fn read(f: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(f) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Reads a JSON file; one that does not have the expected `shape` is damaged.
pub fn read_json(f: &Path, shape: fn(&Value) -> bool) -> io::Result<Found> {
    Ok(read(f)?.map_or(Found::Missing, |bytes| parse(&bytes, shape)))
}

/// Writes a JSON file. The damaged file it would replace is kept beside it.
pub fn write_json(f: &Path, value: &Value, shape: fn(&Value) -> bool) -> io::Result<()> {
    let text = serde_json::to_string_pretty(value)?;
    write(f, text.as_bytes(), |old| {
        !matches!(parse(old, shape), Found::Damaged)
    })
}

/// Writes `f` in one go. What it holds now is looked at first: unreadable, nothing is written;
/// not `sound`, it is put aside under a dated name.
pub fn write(f: &Path, bytes: &[u8], sound: impl Fn(&[u8]) -> bool) -> io::Result<()> {
    let damaged = read(f)?.is_some_and(|old| !sound(&old));
    if let Some(dir) = f.parent() {
        fs::create_dir_all(dir)?;
    }
    put(f, bytes, damaged)
}

/// Written beside, then renamed over: nobody reads half a file. A linked file stays a link, and
/// the rights stay the same.
pub fn replace(f: &Path, bytes: &[u8]) -> io::Result<()> {
    put(f, bytes, false)
}

fn put(f: &Path, bytes: &[u8], keep_old: bool) -> io::Result<()> {
    let real = fs::canonicalize(f).unwrap_or_else(|_| f.to_path_buf());
    let temp = real.with_file_name(format!(".nemos-{}.tmp", crate::app_code::new_id()));
    let done = write_temp(&temp, &real, bytes).and_then(|()| {
        // only once the new text is on the disk: a full disk leaves the old file where it was
        let aside = if keep_old {
            Some(put_aside(&real)?)
        } else {
            None
        };
        fs::rename(&temp, &real).inspect_err(|_| {
            if let Some(aside) = &aside {
                let _ = fs::rename(aside, &real);
            }
        })
    });
    if done.is_err() {
        let _ = fs::remove_file(&temp);
    }
    done
}

fn write_temp(temp: &Path, real: &Path, bytes: &[u8]) -> io::Result<()> {
    let rights = fs::metadata(real).ok().map(|m| m.permissions());
    let mut options = fs::File::options();
    options.write(true).create_new(true);
    #[cfg(unix)]
    if rights.is_some() {
        // closed to others until it gets the rights of the original
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    }
    let mut out = options.open(temp)?;
    out.write_all(bytes)?;
    if let Some(rights) = rights {
        out.set_permissions(rights)?;
    }
    out.sync_all()
}

/// `reglages.json` becomes `reglages.abime-2026-12-28-153000.json`.
fn put_aside(f: &Path) -> io::Result<PathBuf> {
    let part = |p: Option<&std::ffi::OsStr>| p.unwrap_or_default().to_string_lossy().into_owned();
    let (stem, ext) = (part(f.file_stem()), part(f.extension()));
    let stamp = chrono::Local::now().format("%Y-%m-%d-%H%M%S");
    let mut to = f.with_file_name(format!("{stem}.abime-{stamp}.{ext}"));
    let mut n = 2;
    while to.exists() {
        to = f.with_file_name(format!("{stem}.abime-{stamp}-{n}.{ext}"));
        n += 1;
    }
    fs::rename(f, &to)?;
    eprintln!(
        "[Nemos] {} était abîmé : gardé sous le nom {}",
        part(f.file_name()),
        part(to.file_name())
    );
    Ok(to)
}

#[cfg(test)]
mod tests {
    use super::testing::*;
    use super::*;
    use serde_json::json;

    #[test]
    fn a_damaged_file_is_put_aside_once() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("x.json");
        for cut in ["{ \"a\": 1", "[]", "{ \"b\": 2"] {
            fs::write(&f, cut).unwrap();
            assert!(matches!(
                read_json(&f, Value::is_object).unwrap(),
                Found::Damaged
            ));
            assert!(fs::read_to_string(&f).unwrap() == cut);
            write_json(&f, &json!({ "c": 3 }), Value::is_object).unwrap();
            write_json(&f, &json!({ "c": 4 }), Value::is_object).unwrap();
        }
        let mut kept = asides(d.path(), "x");
        kept.sort();
        assert_eq!(kept, ["[]", "{ \"a\": 1", "{ \"b\": 2"]);
        // the three copies and the file: no temporary file left
        assert_eq!(fs::read_dir(d.path()).unwrap().count(), 4);
    }

    #[test]
    fn an_empty_file_and_a_byte_order_mark_are_not_damage() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("x.json");
        fs::write(&f, " \n").unwrap();
        assert!(matches!(
            read_json(&f, Value::is_object).unwrap(),
            Found::Missing
        ));
        fs::write(&f, "\u{feff}{\"a\":1}").unwrap();
        let read = read_json(&f, Value::is_object).unwrap().value();
        assert_eq!(read, Some(json!({ "a": 1 })));
    }

    #[cfg(unix)]
    #[test]
    fn the_rights_and_the_link_stay() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let d = tempfile::tempdir().unwrap();
        let (f, link) = (d.path().join("x.txt"), d.path().join("lien.txt"));
        fs::write(&f, "a").unwrap();
        fs::set_permissions(&f, fs::Permissions::from_mode(0o600)).unwrap();
        symlink(&f, &link).unwrap();
        write(&link, b"b", |_| true).unwrap();
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(fs::read_to_string(&f).unwrap(), "b");
        let mode = fs::metadata(&f).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[cfg(unix)]
    #[test]
    fn a_failed_write_leaves_a_damaged_file_in_place() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("x.json");
        fs::write(&f, "{ cut").unwrap();
        let done = locked(d.path(), || write_json(&f, &json!({}), Value::is_object));
        assert!(done.is_err());
        assert_eq!(fs::read_to_string(&f).unwrap(), "{ cut");
        assert_eq!(fs::read_dir(d.path()).unwrap().count(), 1);
    }
}

/// What the tests of the data files share.
#[cfg(test)]
pub mod testing {
    use std::path::Path;

    /// The contents of the damaged files put aside in `dir`, whose name starts with `stem`.
    pub fn asides(dir: &Path, stem: &str) -> Vec<String> {
        std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .filter(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with(&format!("{stem}.abime-"))
            })
            .map(|e| String::from_utf8_lossy(&std::fs::read(e.path()).unwrap()).into_owned())
            .collect()
    }

    /// Runs `change` on a file that can be written but not read, and returns what it holds afterwards.
    #[cfg(unix)]
    pub fn unreadable(f: &Path, text: &str, change: impl FnOnce()) -> String {
        use std::os::unix::fs::PermissionsExt;
        let mode = |m| std::fs::set_permissions(f, std::fs::Permissions::from_mode(m)).unwrap();
        std::fs::write(f, text).unwrap();
        mode(0o200);
        change();
        mode(0o600);
        std::fs::read_to_string(f).unwrap()
    }

    /// Runs `change` while nothing can be written in `dir`.
    #[cfg(unix)]
    pub fn locked<T>(dir: &Path, change: impl FnOnce() -> T) -> T {
        use std::os::unix::fs::PermissionsExt;
        let mode = |m| std::fs::set_permissions(dir, std::fs::Permissions::from_mode(m)).unwrap();
        mode(0o500);
        let out = change();
        mode(0o700);
        out
    }
}
