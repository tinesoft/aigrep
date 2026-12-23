//! Shared helpers for tests that drive `aigrep-core` against a fixture home.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub mod hashed;
pub mod lines;
pub mod synth;

use aigrep_core::Env;
use tempfile::TempDir;

/// The fixture home of one harness, e.g. `fixture_home("cla")`.
pub fn fixture_home(code: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(code)
        .join("home")
}

/// A private copy of a harness fixture home, plus an empty `AIGREP_HOME`.
pub struct Fixture {
    pub home: TempDir,
    pub aigrep_home: TempDir,
}

impl Fixture {
    pub fn new(code: &str) -> Self {
        let home = TempDir::new().unwrap();
        copy_tree(&fixture_home(code), home.path());
        Fixture {
            home,
            aigrep_home: TempDir::new().unwrap(),
        }
    }

    /// One home holding every harness fixture.
    pub fn all() -> Self {
        let fx = Fixture::empty();
        for code in fixture_codes() {
            copy_tree(&fixture_home(&code), fx.home.path());
        }
        fx
    }

    /// An empty home and an empty `AIGREP_HOME`.
    pub fn empty() -> Self {
        Fixture {
            home: TempDir::new().unwrap(),
            aigrep_home: TempDir::new().unwrap(),
        }
    }

    pub fn env(&self) -> Env {
        Env::new(
            self.home.path().to_path_buf(),
            self.home.path().join(".local/share"),
            [(
                "AIGREP_HOME".to_string(),
                self.aigrep_home.path().display().to_string(),
            )],
        )
    }
}

/// Copies a fixture tree. SQLite stores are committed as SQL text (`<name>.db.sql`,
/// `state.vscdb.sql`); the copy holds the database built from it (`<name>.db`, `state.vscdb`).
pub fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name().to_string_lossy().into_owned();
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &to.join(&name));
        } else if let Some(db) = name.strip_suffix(".sql") {
            let sql = fs::read_to_string(entry.path()).unwrap();
            let conn = rusqlite::Connection::open(to.join(db)).unwrap();
            conn.execute_batch(&sql).unwrap();
        } else {
            fs::copy(entry.path(), to.join(&name)).unwrap();
        }
    }
}

/// The codes of every harness with a fixture.
pub fn fixture_codes() -> Vec<String> {
    let mut codes: Vec<String> =
        fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures"))
            .unwrap()
            .map(|e| e.unwrap().path())
            // Fixture homes only: `semantic` holds the test model, not a store.
            .filter(|p| p.join("home").is_dir())
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
    codes.sort();
    codes
}

/// Every file under `root`, with its contents, keyed by relative path.
pub fn manifest(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else {
                out.insert(
                    path.strip_prefix(root).unwrap().to_path_buf(),
                    fs::read(&path).unwrap(),
                );
            }
        }
    }
    out
}
