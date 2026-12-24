//! The files beside a store file, which [`Adapter::beside`] lists. A store file's own time and size
//! say nothing about them, so a rebuild guard looks at them too, without reading them.

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use super::listing::entries;
use super::{Adapter, StoreFile};

/// `path`, unless it doesn't exist: for a file a session can do without.
pub(super) fn if_any(path: PathBuf) -> Option<PathBuf> {
    (!matches!(path.try_exists(), Ok(false))).then_some(path)
}

/// The JSON files in `dir`. When there are none, or they can't all be listed, `dir` itself is among
/// them, for the ones that are missing.
pub(super) fn json_files_or(dir: &Path) -> Vec<PathBuf> {
    let (mut files, error) = entries(dir);
    files.retain(|p| p.extension().is_some_and(|e| e == "json"));
    if files.is_empty() || error.is_some() {
        files.push(dir.to_path_buf());
    }
    files
}

/// How many of the files beside `file` are there: what the index records when it reads `file`.
pub(crate) fn count(adapter: &dyn Adapter, file: &StoreFile) -> usize {
    let beside = adapter.beside(file);
    beside.iter().filter(|p| p.is_file()).count()
}

/// Whether reading `file` could give less than when the index read it, with `known` files beside
/// it, though `file` itself is unchanged: one of them is missing, or can't be opened.
pub(crate) fn may_give_less(adapter: &dyn Adapter, file: &StoreFile, known: Option<usize>) -> bool {
    let beside = adapter.beside(file);
    let mut there = 0;
    for path in &beside {
        match File::open(path).and_then(|f| f.metadata()) {
            Ok(meta) => there += usize::from(meta.is_file()),
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(_) => return true,
        }
    }
    match known {
        Some(known) => there < known,
        // An index of a schema that didn't record it. A file that went since left its folder
        // changed after `file` was.
        None => there < beside.len() || changed_since(file, &beside),
    }
}

/// Whether a folder that only holds files of `beside` changed after `file` did.
fn changed_since(file: &StoreFile, beside: &[PathBuf]) -> bool {
    let changed = |path: &Path| fs::metadata(path).and_then(|m| m.modified()).ok();
    let (own, at) = (file.path.parent(), changed(&file.path));
    let folders: BTreeSet<&Path> = beside.iter().filter_map(|p| p.parent()).collect();
    let mut others = folders.into_iter().filter(|dir| Some(*dir) != own);
    others.any(|dir| changed(dir) > at)
}
