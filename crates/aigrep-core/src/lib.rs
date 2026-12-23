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
mod rebuild;
mod redact;
pub mod semantic;
mod sources;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};
use semantic::Vectorizer;

pub use browse::{IndexStats, Transcript};
pub use env::Env;
pub use error::{Error, Result, SEMANTIC_OFF};
pub use index::{IndexProgress, IndexState, RescanSummary, StoreProgress};
pub use live::{IndexEvent, Indexer, LiveOptions, Trigger, Watching};
pub use model::*;
pub use parse::{time_of, tokenize, FacetInfo, MatchMode, Token, TokenKind, FACETS};
pub use query::{
    Grouping, HitMessage, ProjectInfo, Query, Search, SessionGroup, SessionHits, SessionSummary,
    Sort, HITS_PER_SESSION, SEMANTIC_HITS,
};
pub use rebuild::{AtStake, DroppedSessions};
pub use redact::{redact, secrets, MARK as REDACTION_MARK};
pub use sources::{note, reads, table as sources_table, Source, Status as SourceStatus};

/// The core facade: an index opened on an `Env`.
pub struct Aigrep {
    env: Env,
    index: index::Index,
    adapters: &'static [&'static dyn adapters::Adapter],
    /// The Semantic model, loaded by the first semantic search or embedding. Shared with every
    /// [`Aigrep::reader`], so the TUI and its background indexer hold one copy.
    semantic: Arc<Mutex<Option<Arc<semantic::SemanticModel>>>>,
}

impl Aigrep {
    /// Opens the index under `AIGREP_HOME` (or the platform data dir), creating it, or rebuilding
    /// it when its format changed. [`Error::WouldDropRemoved`], leaving it untouched, when that
    /// rebuild would drop sessions for good.
    pub fn open(env: Env) -> Result<Self> {
        Self::open_with_adapters(env, adapters::registry())
    }

    /// Like [`Aigrep::open`], but indexing only `adapters` (for tests and tools).
    pub fn open_with_adapters(
        env: Env,
        adapters: &'static [&'static dyn adapters::Adapter],
    ) -> Result<Self> {
        Self::open_index(env, adapters, None)
    }

    /// [`Aigrep::open`] once the user has confirmed [`Error::WouldDropRemoved`]: an index of
    /// another format, or a damaged one, is deleted and created again. It refuses again, over
    /// what is at stake now, when that is more than they `agreed` to. An index of the current
    /// format opens as it is.
    pub fn open_dropping(env: Env, agreed: &AtStake) -> Result<Self> {
        Self::open_dropping_with_adapters(env, adapters::registry(), agreed)
    }

    /// Like [`Aigrep::open_dropping`], but indexing only `adapters`.
    pub fn open_dropping_with_adapters(
        env: Env,
        adapters: &'static [&'static dyn adapters::Adapter],
        agreed: &AtStake,
    ) -> Result<Self> {
        Self::open_index(env, adapters, Some(agreed))
    }

    fn open_index(
        env: Env,
        adapters: &'static [&'static dyn adapters::Adapter],
        agreed: Option<&AtStake>,
    ) -> Result<Self> {
        let index = index::Index::open(&env, adapters, agreed)?;
        Ok(Aigrep {
            env,
            index,
            adapters,
            semantic: Arc::default(),
        })
    }

    /// Brings the index in step with the stores: re-reads only the store files that changed, and
    /// keeps or deletes the removed sessions as `config.toml`'s `[index] removed` says, read at
    /// each rescan. Reports progress after each commit.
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
            semantic: self.semantic.clone(),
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

    /// Writes each of the `dropped` sessions, from the index `env` locates, to `dir` (created if
    /// missing), as one redacted Markdown file with front matter. Works on an index
    /// [`Aigrep::open`] refuses, and leaves it untouched. Never overwrites a file. Reports how
    /// many are written after each, and returns the files.
    pub fn export_dropped(
        env: &Env,
        dropped: &DroppedSessions,
        dir: &Path,
        on_progress: &mut dyn FnMut(usize),
    ) -> Result<Vec<PathBuf>> {
        rebuild::export(&env.index_path(), dropped, dir, on_progress)
    }

    /// Deletes the index and rebuilds it from every store, unless [`Aigrep::check_rebuild`]
    /// refuses.
    pub fn rebuild(&mut self, on_progress: &mut dyn FnMut(IndexProgress)) -> Result<RescanSummary> {
        self.check_rebuild()?;
        self.start_over(on_progress)
    }

    /// [`Error::WouldDropRemoved`] when a rebuild would drop sessions for good. What is at stake is
    /// what the stores hold now, whatever the last rescan saw. The index stays as it is.
    pub fn check_rebuild(&self) -> Result<()> {
        rebuild::check(&self.index.conn, &self.env, self.adapters)
    }

    /// [`Aigrep::rebuild`] once the user has confirmed [`Error::WouldDropRemoved`]. It refuses
    /// again, over what is at stake now, when that is more than they `agreed` to.
    pub fn rebuild_dropping(
        &mut self,
        agreed: &AtStake,
        on_progress: &mut dyn FnMut(IndexProgress),
    ) -> Result<RescanSummary> {
        match self.check_rebuild() {
            Err(Error::WouldDropRemoved(now)) if agreed.covers(&now) => {}
            checked => checked?,
        }
        self.start_over(on_progress)
    }

    fn start_over(&mut self, on_progress: &mut dyn FnMut(IndexProgress)) -> Result<RescanSummary> {
        self.index.reset()?;
        self.rescan(on_progress)
    }

    /// How many removed sessions the index holds, the ones [`Aigrep::prune_removed`] drops.
    pub fn removed_count(&self) -> Result<usize> {
        index::removed_count(&self.index.conn)
    }

    /// The sessions no store holds any more, whether or not a rescan has marked them removed: the
    /// ones that go once `[index] removed` is `delete`. Those in a store that can't be read now
    /// aren't among them.
    pub fn removable(&self) -> Result<DroppedSessions> {
        rebuild::removable(&self.index.conn, &self.env, self.adapters)
    }

    /// Drops every removed session from the index, with its messages and vectors, whatever
    /// `[index] removed` says. Returns how many.
    pub fn prune_removed(&mut self) -> Result<usize> {
        self.index.prune_removed()
    }

    /// Runs a query. Invalid tokens are ignored; only an invalid regex is an error.
    pub fn search(&self, query: &Query) -> Result<Search> {
        self.search_at(query, Utc::now())
    }

    /// [`Aigrep::search`] as if it were `now`: recency and `after:7d`-style facets use it.
    pub fn search_at(&self, query: &Query, now: DateTime<Utc>) -> Result<Search> {
        if query.mode != MatchMode::Semantic {
            return query::search(&self.index.conn, query, now);
        }
        let model = self.semantic_model()?;
        self.search_semantic(&model, query, model.manifest().tuning(), now)
    }

    /// A semantic search with a [`semantic::Tuning`] of its own instead of the model's: how the
    /// eval set (`tests/semantic_eval.rs`) tunes the threshold and the fusion constant.
    #[doc(hidden)]
    pub fn search_tuned(
        &self,
        query: &Query,
        tuning: semantic::Tuning,
        now: DateTime<Utc>,
    ) -> Result<Search> {
        let model = self.semantic_model()?;
        self.search_semantic(&model, query, tuning, now)
    }

    fn search_semantic(
        &self,
        model: &semantic::SemanticModel,
        query: &Query,
        tuning: semantic::Tuning,
        now: DateTime<Utc>,
    ) -> Result<Search> {
        // The free text is embedded once per Query.
        let vector = match query::semantic_text(query) {
            Some(text) => Some(model.embed_query(&text)?),
            None => None,
        };
        query::search_semantic(
            &self.index.conn,
            query,
            vector.as_deref(),
            model.id(),
            tuning,
            now,
        )
    }

    /// The installed Semantic model, loaded once; [`Error::SemanticOff`] without one.
    fn semantic_model(&self) -> Result<Arc<semantic::SemanticModel>> {
        let mut slot = self.semantic.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(model) = &*slot {
            return Ok(model.clone());
        }
        let model =
            Arc::new(semantic::SemanticModel::installed(&self.env)?.ok_or(Error::SemanticOff)?);
        *slot = Some(model.clone());
        Ok(model)
    }

    /// Gives every user and agent message without a vector one from the installed Semantic model
    /// (dropping the vectors of any other model first). Reports (done, total) messages after
    /// each committed batch; returns how many were embedded. [`Error::SemanticOff`] without a
    /// model.
    pub fn embed_missing(&mut self, on_progress: &mut dyn FnMut(usize, usize)) -> Result<usize> {
        let model = self.semantic_model()?;
        self.embed_missing_with(&*model, on_progress)
    }

    /// [`Aigrep::embed_missing`] with any [`semantic::Vectorizer`] (one that wraps the model to
    /// watch what it is given).
    pub fn embed_missing_with(
        &mut self,
        vectorizer: &dyn semantic::Vectorizer,
        on_progress: &mut dyn FnMut(usize, usize),
    ) -> Result<usize> {
        index::embed_missing(&self.index.conn, vectorizer, None, on_progress)
    }

    /// Embeds at most `max` of the messages without a vector, in one committed batch: the live
    /// indexer's step between commands. Returns how many it embedded (0 once every message has
    /// one). [`Error::SemanticOff`] without a model.
    pub(crate) fn embed_next(&mut self, max: usize) -> Result<usize> {
        let model = self.semantic_model()?;
        index::embed_missing(&self.index.conn, &*model, Some(max), &mut |_, _| {})
    }

    /// The installed Semantic model, its Semantic coverage and disk size; `None` while semantic
    /// search is off. Cheap enough for every start screen: it never loads the model.
    pub fn semantic_status(&self) -> Result<Option<semantic::SemanticStatus>> {
        let Some(manifest) = semantic::installed(&self.env)? else {
            return Ok(None);
        };
        let (embedded, total, vectors) = index::semantic_counts(&self.index.conn, &manifest.id)?;
        Ok(Some(semantic::SemanticStatus {
            bytes: manifest.files.iter().map(|f| f.size).sum::<u64>() + vectors,
            model: manifest.id,
            embedded,
            total,
        }))
    }

    /// Installs the Semantic model in `source` (a tar file or a folder) under
    /// [`Env::semantic_dir`], replacing any other; see [`semantic::install`].
    /// Every vector goes unless the model installed before had the very same files: vectors of
    /// two models (or two versions of one) can't be compared.
    pub fn install_semantic_model(&mut self, source: &Path) -> Result<semantic::Manifest> {
        self.install_checked(source, None)
    }

    /// [`Aigrep::install_semantic_model`] for a pinned model's download: refused, keeping the
    /// model installed before, when `source` holds a model whose id isn't `id`.
    pub fn install_semantic_model_as(
        &mut self,
        source: &Path,
        id: &str,
    ) -> Result<semantic::Manifest> {
        self.install_checked(source, Some(id))
    }

    fn install_checked(&mut self, source: &Path, id: Option<&str>) -> Result<semantic::Manifest> {
        let before = semantic::installed(&self.env)?;
        let manifest = match id {
            Some(id) => semantic::install_as(&self.env, source, id)?,
            None => semantic::install(&self.env, source)?,
        };
        *self.semantic.lock().unwrap_or_else(|e| e.into_inner()) = None;
        if before.is_none_or(|b| b.id != manifest.id || b.files != manifest.files) {
            index::delete_vectors(&self.index.conn)?;
        }
        Ok(manifest)
    }

    /// Turns semantic search off: deletes the Semantic model and every vector. Returns what
    /// was there, `None` when semantic search was already off.
    pub fn remove_semantic_model(&mut self) -> Result<Option<semantic::SemanticStatus>> {
        let status = self.semantic_status()?;
        *self.semantic.lock().unwrap_or_else(|e| e.into_inner()) = None;
        index::delete_vectors(&self.index.conn)?;
        semantic::remove_all(&self.env)?;
        Ok(status)
    }

    /// Every hit `query` has in one session, uncapped, in message order: for a session listed
    /// past the query's hit budget (its `hits` empty), once it is opened. In semantic mode, its
    /// Hits by meaning and by words; [`Error::SemanticOff`] without a Semantic model.
    pub fn session_hits(&self, key: &SessionKey, query: &Query) -> Result<Vec<HitMessage>> {
        if query.mode != MatchMode::Semantic {
            return query::session_hits(&self.index.conn, key, query);
        }
        let model = self.semantic_model()?;
        let vector = match query::semantic_text(query) {
            Some(text) => Some(model.embed_query(&text)?),
            None => None,
        };
        query::session_hits_semantic(
            &self.index.conn,
            key,
            query,
            vector.as_deref(),
            model.id(),
            model.manifest().threshold(),
        )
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
    /// fresh snapshot copy). `None` for a removed session, and when the store file, or the
    /// session in it, is gone. Nothing read here is written anywhere.
    pub fn reveal(&self, session: &SessionSummary) -> Result<Option<Transcript>> {
        let key = &session.key;
        let Some(adapter) = self.adapters.iter().find(|a| a.info().id == key.harness) else {
            return Ok(None);
        };
        if session.removed || !session.source_path.exists() {
            return Ok(None);
        }
        let Some(file) = adapters::discover(*adapter, &self.env)
            .files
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
