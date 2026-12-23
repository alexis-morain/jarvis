// One agenda per data folder (#668): the events only live in memory, so the server routes and the
// Dialogue must read the same instance.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use crate::agenda::Agenda;

static AGENDAS: OnceLock<Mutex<HashMap<PathBuf, Agenda>>> = OnceLock::new();

/// The agenda of this data folder, created on first use and shared afterwards.
pub fn get(data_dir: &Path) -> Agenda {
    let mut map = AGENDAS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    map.entry(data_dir.to_path_buf())
        .or_insert_with(|| Agenda::new(data_dir))
        .clone()
}
