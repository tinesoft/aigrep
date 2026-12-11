//! Core library for aigrep: session model, harness adapters, index, query and secret redaction.
//!
//! The binary uses the core only through [`Aigrep`], opened on an injected [`Env`].

pub mod adapters;
mod env;
mod error;
mod index;
pub mod model;
mod query;

use std::path::Path;

use chrono::Utc;

pub use env::Env;
pub use error::{Error, Result};
pub use index::{IndexProgress, RescanSummary};
pub use model::*;
pub use query::{HitResult, Query, ResultGroup, SearchResults, SessionResult, SessionSummary};

/// The core facade: an index opened on an `Env`.
pub struct Aigrep {
    env: Env,
    index: index::Index,
    adapters: &'static [&'static dyn adapters::Adapter],
}

impl Aigrep {
    /// Opens the index under `AIGREP_HOME` (or the platform data dir), creating it, or rebuilding
    /// it when its format changed.
    pub fn open(env: Env) -> Result<Self> {
        Self::open_with_adapters(env, adapters::registry())
    }

    /// Like [`Aigrep::open`], but indexing only `adapters` (for tests and tools).
    pub fn open_with_adapters(
        env: Env,
        adapters: &'static [&'static dyn adapters::Adapter],
    ) -> Result<Self> {
        let index = index::Index::open(&env.index_dir())?;
        Ok(Aigrep {
            env,
            index,
            adapters,
        })
    }

    /// Brings the index in step with the stores: re-reads only the store files that changed and
    /// removes what the stores no longer hold. Reports progress after each commit.
    pub fn rescan(&mut self, on_progress: &mut dyn FnMut(IndexProgress)) -> Result<RescanSummary> {
        self.index.rescan(self.adapters, &self.env, on_progress)
    }

    /// Deletes the index and rebuilds it from every store.
    pub fn rebuild(&mut self, on_progress: &mut dyn FnMut(IndexProgress)) -> Result<RescanSummary> {
        self.index.reset()?;
        self.rescan(on_progress)
    }

    pub fn search(&self, query: &Query) -> Result<SearchResults> {
        query::search(&self.index.conn, query, Utc::now())
    }

    /// The index database file.
    pub fn index_path(&self) -> &Path {
        self.index.path()
    }
}
