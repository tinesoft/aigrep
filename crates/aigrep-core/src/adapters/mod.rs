//! Harness adapters: one per harness, behind a small trait, listed in a static registry.

use std::path::PathBuf;

use serde::Serialize;

use crate::model::{AdapterInfo, Session};
use crate::Env;

mod claude_code;

/// A rescan unit: one file of a harness store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreFile {
    pub path: PathBuf,
    /// `StoreDesc::id` of the store the file belongs to.
    pub store: &'static str,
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

static REGISTRY: &[&dyn Adapter] = &[&claude_code::ClaudeCode];

/// Every adapter, in the adapter table's order.
pub fn registry() -> &'static [&'static dyn Adapter] {
    REGISTRY
}
