//! Snapshot copies of SQLite stores. A harness keeps its database open in WAL mode, and opening
//! it, even read-only, can create `-wal`/`-shm` files next to it. So the core copies the database
//! with its `-wal` and `-shm` files into a temp dir under the index dir, the adapter reads the
//! copy, and the copy is deleted when the snapshot drops.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use tempfile::TempDir;

/// The sidecar files SQLite keeps next to a WAL database.
pub(crate) const SIDECARS: [&str; 2] = ["-wal", "-shm"];

/// `<db><suffix>`, e.g. `opencode.db-wal`.
pub(crate) fn sidecar(db: &Path, suffix: &str) -> PathBuf {
    let mut name = OsString::from(db.as_os_str());
    name.push(suffix);
    PathBuf::from(name)
}

pub(crate) struct Snapshot {
    dir: TempDir,
    db: PathBuf,
}

impl Snapshot {
    /// Copies `db` and its sidecars into a new temp dir under `parent`.
    pub(crate) fn take(db: &Path, parent: &Path) -> io::Result<Snapshot> {
        fs::create_dir_all(parent)?;
        let dir = tempfile::Builder::new()
            .prefix("snapshot-")
            .tempdir_in(parent)?;
        let copy = dir.path().join(db.file_name().unwrap_or_default());
        copy_writable(db, &copy)?;
        for suffix in SIDECARS {
            match copy_writable(&sidecar(db, suffix), &sidecar(&copy, suffix)) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        }
        Ok(Snapshot { dir, db: copy })
    }

    pub(crate) fn db(&self) -> &Path {
        &self.db
    }
}

/// `fs::copy` keeps the source's permissions; a copy of a read-only store must stay writable so
/// SQLite can replay its WAL and the copy can be deleted (Windows refuses to delete read-only
/// files).
fn copy_writable(from: &Path, to: &Path) -> io::Result<()> {
    fs::copy(from, to)?;
    let mut perms = fs::metadata(to)?.permissions();
    if perms.readonly() {
        #[allow(clippy::permissions_set_readonly_false)]
        perms.set_readonly(false);
        fs::set_permissions(to, perms)?;
    }
    Ok(())
}

impl Drop for Snapshot {
    fn drop(&mut self) {
        let parent = self.dir.path().parent().map(Path::to_path_buf);
        let _ = fs::remove_dir_all(self.dir.path());
        // Leave no empty snapshots dir behind; another reader may still be using it.
        if let Some(parent) = parent {
            let _ = fs::remove_dir(parent);
        }
    }
}
