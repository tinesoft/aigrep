//! Finding store files without ever taking "couldn't look" for "nothing there": an adapter lists
//! folders only through a [`Listing`], and [`Discovery::missing`] says why a store file the index
//! knows wasn't found.

use std::cell::RefCell;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use super::{Adapter, StoreFile};
use crate::Env;

/// Lists folders for an adapter's `discover`, and remembers what it couldn't look into. A folder
/// that doesn't exist is an empty one.
#[derive(Debug, Default)]
pub struct Listing {
    unseen: RefCell<Vec<PathBuf>>,
    passed_over: RefCell<Vec<(PathBuf, Option<PathBuf>)>>,
}

impl Listing {
    /// The paths in `dir`, sorted. What can't be listed is left out, and remembered.
    pub fn entries(&self, dir: &Path) -> Vec<PathBuf> {
        let (entries, error) = entries(dir);
        if error.is_some() {
            self.unseen.borrow_mut().push(dir.to_path_buf());
        }
        entries
    }

    /// The folders in `dir`, sorted.
    pub fn dirs(&self, dir: &Path) -> Vec<PathBuf> {
        let mut out = self.entries(dir);
        out.retain(|p| p.is_dir());
        out
    }

    /// The settings that say where the stores are couldn't be read, so any store file may be
    /// missing from what is found.
    pub(super) fn settings_unread(&self) {
        // Every path is under the empty one.
        self.unseen.borrow_mut().push(PathBuf::new());
    }

    /// `file` exists, but the harness reads `instead` now, or nothing (`None`): it no longer
    /// keeps the session in `file`.
    pub(super) fn pass_over(&self, file: PathBuf, instead: Option<&Path>) {
        let instead = instead.map(Path::to_path_buf);
        self.passed_over.borrow_mut().push((file, instead));
    }

    /// The first of `files` that exists, passing over the others.
    pub(super) fn first_file(&self, files: impl IntoIterator<Item = PathBuf>) -> Option<PathBuf> {
        let mut files = files.into_iter().filter(|p| p.is_file());
        let first = files.next()?;
        files.for_each(|p| self.pass_over(p, Some(&first)));
        Some(first)
    }
}

/// The paths in `dir`, sorted, and why some or all of them couldn't be listed. A folder that
/// doesn't exist is an empty one.
pub(super) fn entries(dir: &Path) -> (Vec<PathBuf>, Option<io::Error>) {
    let mut out = vec![];
    let mut error = None;
    match fs::read_dir(dir) {
        Ok(entries) => {
            for entry in entries {
                match entry {
                    Ok(entry) => out.push(entry.path()),
                    Err(e) => error = Some(e),
                }
            }
        }
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {}
        Err(e) => error = Some(e),
    }
    out.sort();
    (out, error)
}

/// What looking for a harness's store files found.
#[derive(Debug)]
pub struct Discovery {
    /// The store files, in the adapter's order.
    pub files: Vec<StoreFile>,
    /// Where it couldn't look: store files under these paths may be missing from `files`.
    unseen: Vec<PathBuf>,
    /// See [`Listing::pass_over`].
    passed_over: Vec<(PathBuf, Option<PathBuf>)>,
}

/// Looks for the store files of `adapter`'s harness.
pub fn discover(adapter: &dyn Adapter, env: &Env) -> Discovery {
    let listing = Listing::default();
    let files = adapter.discover(env, &listing);
    Discovery {
        files,
        unseen: listing.unseen.into_inner(),
        passed_over: listing.passed_over.into_inner(),
    }
}

/// Why a store file the index knows isn't among the files found.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Missing {
    /// It no longer exists, or the harness no longer reads it.
    Gone,
    /// The harness reads this file instead.
    Replaced(PathBuf),
    /// It exists, and the user's settings leave it out.
    LeftOut,
    /// Nobody can tell: a folder, or the settings, couldn't be read.
    Unknown,
}

impl Discovery {
    /// Why `path`, which isn't among the files found, is missing.
    pub(crate) fn missing(&self, path: &Path) -> Missing {
        match path.try_exists() {
            Ok(false) => return Missing::Gone,
            Err(_) => return Missing::Unknown,
            Ok(true) => {}
        }
        if let Some((_, instead)) = self.passed_over.iter().find(|(p, _)| p == path) {
            return match instead {
                Some(instead) => Missing::Replaced(instead.clone()),
                None => Missing::Gone,
            };
        }
        if self.unseen.iter().any(|dir| path.starts_with(dir)) {
            return Missing::Unknown;
        }
        Missing::LeftOut
    }
}
