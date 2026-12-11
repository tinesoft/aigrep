//! Shared helpers for tests that drive `aigrep-core` against a fixture home.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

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

pub fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let dest = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &dest);
        } else {
            fs::copy(entry.path(), dest).unwrap();
        }
    }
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
