//! Harness adapters: one per harness, behind a small trait, listed in a static registry.

use std::path::PathBuf;

use serde::Serialize;

use crate::model::{AdapterInfo, Session};
use crate::Env;

mod claude_code;
mod codex;
mod common;

/// A rescan unit: one file of a harness store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreFile {
    pub path: PathBuf,
    /// `StoreDesc::id` of the store the file belongs to.
    pub store: &'static str,
    /// A SQLite database. Its rescan key covers the `-wal` file too, and adapters read it from a
    /// snapshot copy the core makes (see [`read_store`]), never from the live file.
    pub sqlite: bool,
    /// The snapshot copy of a SQLite store, set by the core while the adapter reads it.
    pub snapshot: Option<PathBuf>,
}

impl StoreFile {
    /// A plain file (JSONL, JSON, Markdown, …), read in place.
    pub fn file(path: PathBuf, store: &'static str) -> Self {
        StoreFile {
            path,
            store,
            sqlite: false,
            snapshot: None,
        }
    }

    /// A SQLite database, read from a snapshot copy.
    pub fn sqlite(path: PathBuf, store: &'static str) -> Self {
        StoreFile {
            sqlite: true,
            ..StoreFile::file(path, store)
        }
    }
}

/// Something an adapter could not read, reported in Sources instead of failing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum AdapterWarning {
    UnknownSchema { version: String },
    Encrypted { count: u32 },
    ParseErrors { count: u32, first: String },
    StoreUnreadable { path: PathBuf, why: String },
}

/// Receives what an adapter reads from one store file.
pub trait Sink {
    fn session(&mut self, session: Session);
    fn warning(&mut self, warning: AdapterWarning);
}

/// A sink that keeps everything, for tests and tools.
#[derive(Debug, Default)]
pub struct Collect {
    pub sessions: Vec<Session>,
    pub warnings: Vec<AdapterWarning>,
}

impl Sink for Collect {
    fn session(&mut self, session: Session) {
        self.sessions.push(session);
    }
    fn warning(&mut self, warning: AdapterWarning) {
        self.warnings.push(warning);
    }
}

/// Finds and reads one harness's stores. Adapters only see the injected `Env`.
pub trait Adapter: Sync {
    fn info(&self) -> &'static AdapterInfo;
    /// The store files to read, in a stable order.
    fn discover(&self, env: &Env) -> Vec<StoreFile>;
    /// Reads one store file. A parse error skips a record or a session, never the adapter.
    fn read(&self, file: &StoreFile, env: &Env, out: &mut dyn Sink);
}

static REGISTRY: &[&dyn Adapter] = &[&claude_code::ClaudeCode, &codex::Codex];

/// Every adapter, in the adapter table's order.
pub fn registry() -> &'static [&'static dyn Adapter] {
    REGISTRY
}
