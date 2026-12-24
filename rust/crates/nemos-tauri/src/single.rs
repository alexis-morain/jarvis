// One Nemos at a time. The port alone does not say it: a Nemos stuck while starting (an antivirus holding it,
// a webview that never comes) answers nothing, and each click on the icon added another stuck one.

use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

pub enum Start {
    /// Nobody else: the lock lasts as long as the file is held. None when the folder refuses locks.
    First(Option<File>),
    /// Another Nemos answers and was asked to show itself.
    Running,
    /// Another Nemos holds the lock and never answered. Hold the file while saying so.
    Stuck(Option<File>),
    /// Another copy is already waiting for the stuck one: it will be the one to say it.
    Waited,
}

/// The system drops the lock when the process ends, even killed: no stale file to clean.
fn lock(path: &Path) -> io::Result<Option<File>> {
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(e)) => Err(e),
    }
}

/// `answers` asks the Nemos of this port. A first one still starting, or one quitting before an update
/// restarts it, gets `patience` to answer or to let go. `quiet`: started with the session, nothing to say.
pub fn start(
    dir: &Path,
    port: u16,
    quiet: bool,
    patience: Duration,
    answers: impl Fn() -> bool,
) -> Start {
    // a version before this lock only has its port
    if answers() {
        return Start::Running;
    }
    let begin = Instant::now();
    let mut waiting = None;
    loop {
        match lock(&dir.join(format!("nemos-{port}.lock"))) {
            Ok(Some(file)) => return Start::First(Some(file)),
            // no lock here: better two Nemos than none
            Err(_) => return Start::First(None),
            Ok(None) => {}
        }
        if !quiet && waiting.is_none() {
            match lock(&dir.join(format!("nemos-{port}-attente.lock"))) {
                Ok(None) => return Start::Waited,
                other => waiting = other.ok().flatten(),
            }
        }
        if answers() {
            return Start::Running;
        }
        if begin.elapsed() >= patience {
            return Start::Stuck(waiting);
        }
        std::thread::sleep(Duration::from_millis(300));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    const NOW: Duration = Duration::ZERO;

    fn folder(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("nemos-single-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn stuck_copies_do_not_pile_up() {
        let dir = folder("pile");
        let first = start(&dir, 1, false, NOW, || false);
        assert!(matches!(first, Start::First(Some(_))));
        let second = start(&dir, 1, false, NOW, || false);
        assert!(matches!(second, Start::Stuck(Some(_))));
        // the second one is showing its message: the next clicks end at once
        assert!(matches!(
            start(&dir, 1, false, Duration::from_secs(60), || false),
            Start::Waited
        ));
        // another port is another Nemos
        assert!(matches!(
            start(&dir, 2, false, NOW, || false),
            Start::First(Some(_))
        ));
        // the first one gone, Nemos starts again
        drop((first, second));
        assert!(matches!(
            start(&dir, 1, false, NOW, || false),
            Start::First(Some(_))
        ));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_first_one_still_starting_is_waited_for() {
        let dir = folder("slow");
        let _first = start(&dir, 1, false, NOW, || false);
        let asked = Cell::new(0);
        let second = start(&dir, 1, false, Duration::from_secs(30), || {
            asked.set(asked.get() + 1);
            asked.get() > 2
        });
        assert!(matches!(second, Start::Running));
    }

    #[test]
    fn a_folder_without_locks_does_not_stop_nemos() {
        let dir = folder("none").join("missing");
        assert!(matches!(
            start(&dir, 1, false, NOW, || false),
            Start::First(None)
        ));
    }
}
