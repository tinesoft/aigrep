//! Core library for aigrep: session model, harness adapters, index, query and secret redaction.
//!
//! The binary uses the core only through [`Aigrep`], opened on an injected [`Env`].

pub mod actions;
pub mod adapters;
mod browse;
pub mod config;
mod env;
mod error;
pub mod export;
pub mod format;
pub mod hook;
mod index;
mod live;
pub mod model;
mod parse;
mod query;
mod redact;
mod sources;

use std::path::Path;

use chrono::{DateTime, Utc};

pub use browse::{IndexStats, Transcript};
pub use env::Env;
pub use error::{Error, Result};
pub use index::{IndexProgress, IndexState, RescanSummary, StoreProgress};
pub use live::{IndexEvent, Indexer, LiveOptions, Trigger, Watching};
pub use model::*;
pub use parse::{time_of, tokenize, MatchMode, Token, TokenKind};
pub use query::{
    Grouping, HitMessage, ProjectInfo, Query, Search, SessionGroup, SessionHits, SessionSummary,
    Sort, HITS_PER_SESSION,
};
pub use redact::{redact, secrets, MARK as REDACTION_MARK};
pub use sources::{note, reads, table as sources_table, Source, Status as SourceStatus};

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
        self.index.rescan(
            self.adapters,
            &self.env,
            index::Reread::Changed,
            on_progress,
        )
    }

    /// [`Aigrep::rescan`] limited to `harnesses`.
    pub fn rescan_harnesses(
        &mut self,
        harnesses: &[HarnessId],
        on_progress: &mut dyn FnMut(IndexProgress),
    ) -> Result<RescanSummary> {
        let adapters: Vec<&dyn adapters::Adapter> = self
            .adapters
            .iter()
            .copied()
            .filter(|a| harnesses.contains(&a.info().id))
            .collect();
        self.index
            .rescan(&adapters, &self.env, index::Reread::Changed, on_progress)
    }

    /// Re-reads every store file, whatever its rescan key. Sessions whose content is unchanged
    /// are left alone, so readers keep seeing them throughout.
    pub fn reindex(&mut self, on_progress: &mut dyn FnMut(IndexProgress)) -> Result<RescanSummary> {
        self.index
            .rescan(self.adapters, &self.env, index::Reread::All, on_progress)
    }

    /// What opening found: an existing index, a new one (first run) or a rebuilt one.
    pub fn state(&self) -> IndexState {
        self.index.state
    }

    /// The environment the index was opened with.
    pub fn env(&self) -> &Env {
        &self.env
    }

    /// A second, read-only facade on the same index: it sees each batch another facade (an
    /// [`Indexer`]) commits, without waiting for the rescan to finish.
    pub fn reader(&self) -> Result<Aigrep> {
        Ok(Aigrep {
            env: self.env.clone(),
            index: self.index.reader()?,
            adapters: self.adapters,
        })
    }

    /// Rescans only `harness`'s stores (Sources' `enter`).
    pub fn rescan_harness(
        &mut self,
        harness: HarnessId,
        on_progress: &mut dyn FnMut(IndexProgress),
    ) -> Result<RescanSummary> {
        self.rescan_harnesses(&[harness], on_progress)
    }

    /// Every registered harness in table order, with what the index holds for it.
    pub fn sources(&self) -> Result<Vec<Source>> {
        sources::sources(&self.index.conn, self.adapters)
    }

    /// Deletes the index and rebuilds it from every store.
    pub fn rebuild(&mut self, on_progress: &mut dyn FnMut(IndexProgress)) -> Result<RescanSummary> {
        self.index.reset()?;
        self.rescan(on_progress)
    }

    /// Runs a query. Invalid tokens are ignored; only an invalid regex is an error.
    pub fn search(&self, query: &Query) -> Result<Search> {
        self.search_at(query, Utc::now())
    }

    /// [`Aigrep::search`] as if it were `now`: recency and `after:7d`-style facets use it.
    pub fn search_at(&self, query: &Query, now: DateTime<Utc>) -> Result<Search> {
        query::search(&self.index.conn, query, now)
    }

    /// Every hit `query` has in one session, uncapped, in message order: for a session listed
    /// past the query's hit budget (its `hits` empty), once it is opened.
    pub fn session_hits(&self, key: &SessionKey, query: &Query) -> Result<Vec<HitMessage>> {
        query::session_hits(&self.index.conn, key, query)
    }

    /// Visible sessions with a message that touched `path`, newest first. A relative path
    /// matches any recorded path ending with its components.
    pub fn sessions_touching(&self, path: &Path) -> Result<Vec<SessionSummary>> {
        query::sessions_touching(&self.index.conn, path)
    }

    /// The visible session with this key, or `None` when the index doesn't hold it.
    pub fn session(&self, key: &SessionKey) -> Result<Option<SessionSummary>> {
        query::session(&self.index.conn, key)
    }

    /// Every distinct project folder of the visible sessions, with its session count, harnesses
    /// and when it was last seen (the TUI checks each once at startup for orphans).
    pub fn projects(&self) -> Result<Vec<ProjectInfo>> {
        query::projects(&self.index.conn)
    }

    /// Totals over the visible sessions: sessions, projects, harnesses, stores and sizes.
    pub fn stats(&self) -> Result<IndexStats> {
        browse::stats(&self.index.conn, self.index.path())
    }

    /// A session's messages in order, redacted as indexed; empty when it isn't indexed.
    pub fn session_messages(&self, key: &SessionKey) -> Result<Vec<Message>> {
        browse::session_messages(&self.index.conn, key)
    }

    /// A session's messages for the reader, with the truncated ones marked.
    pub fn transcript(&self, key: &SessionKey) -> Result<Transcript> {
        browse::transcript(&self.index.conn, key)
    }

    /// Re-reads `session` from its store file, unredacted and uncapped (SQLite stores from a
    /// fresh snapshot copy). `None` when the store file, or the session in it, is gone. Nothing
    /// read here is written anywhere.
    pub fn reveal(&self, session: &SessionSummary) -> Result<Option<Transcript>> {
        let key = &session.key;
        let Some(adapter) = self.adapters.iter().find(|a| a.info().id == key.harness) else {
            return Ok(None);
        };
        if !session.source_path.exists() {
            return Ok(None);
        }
        let Some(file) = adapter
            .discover(&self.env)
            .into_iter()
            .find(|f| f.path == session.source_path)
        else {
            return Ok(None);
        };
        let mut sink = adapters::Collect::default();
        adapters::read_store(*adapter, &file, &self.env, &mut sink);
        Ok(sink
            .sessions
            .into_iter()
            .find(|s| s.key == *key)
            .map(|s| Transcript {
                messages: s.messages,
                truncated: Default::default(),
            }))
    }

    /// The index database file.
    pub fn index_path(&self) -> &Path {
        self.index.path()
    }
}
