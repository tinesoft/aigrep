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
pub use index::IndexProgress;
pub use model::*;
pub use query::{HitResult, Query, ResultGroup, SearchResults, SessionResult, SessionSummary};

/// The core facade: an index opened on an `Env`.
pub struct Aigrep {
    env: Env,
    index: index::Index,
}

impl Aigrep {
    /// Opens the index under `AIGREP_HOME` (or the platform data dir), creating it, or rebuilding
    /// it when its format changed.
    pub fn open(env: Env) -> Result<Self> {
        let index = index::Index::open(&env.index_dir())?;
        Ok(Aigrep { env, index })
    }

    /// Re-reads every harness store into the index, reporting progress after each commit.
    pub fn rescan(&mut self, on_progress: &mut dyn FnMut(IndexProgress)) -> Result<()> {
        self.index.rescan(&self.env, on_progress)
    }

    pub fn search(&self, query: &Query) -> Result<SearchResults> {
        query::search(&self.index.conn, query, Utc::now())
    }

    /// The index database file.
    pub fn index_path(&self) -> &Path {
        self.index.path()
    }
}
