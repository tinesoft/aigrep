//! Harness adapters: one per harness, behind a small trait, listed in a static registry.

use std::collections::BTreeSet;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::model::{AdapterInfo, Session};
use crate::Env;

pub(crate) use listing::Missing;
pub use listing::{discover, Discovery, Listing};

mod aider;
mod antigravity;
pub(crate) mod beside;
mod claude_code;
mod cline;
mod codex;
mod common;
mod continue_dev;
mod copilot_cli;
mod copilot_vscode;
mod cursor;
mod devin;
mod factory_droid;
mod formats;
mod goose;
mod grok_build;
mod kilo_code;
mod kiro;
mod listing;
mod opencode;
mod qwen_code;
pub(crate) mod snapshot;
mod tool_calls;
mod vibe;
mod zed;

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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AdapterWarning {
    UnknownSchema { version: String },
    Encrypted { count: u32 },
    ParseErrors { count: u32, first: String },
    StoreUnreadable { path: PathBuf, why: String },
}

impl AdapterWarning {
    /// `unknown_schema`, `encrypted`, `parse_errors` or `store_unreadable`.
    pub fn kind(&self) -> &'static str {
        match self {
            AdapterWarning::UnknownSchema { .. } => "unknown_schema",
            AdapterWarning::Encrypted { .. } => "encrypted",
            AdapterWarning::ParseErrors { .. } => "parse_errors",
            AdapterWarning::StoreUnreadable { .. } => "store_unreadable",
        }
    }
}

/// The sessions of a store file that a read may have left out: they may still be in it, so nobody
/// may take them for removed ones.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Lost {
    /// None: the sessions given are all the file holds.
    #[default]
    Nothing,
    /// At most the ones with these ids.
    Sessions(BTreeSet<String>),
    /// Nobody can tell which.
    Unknown,
}

impl Lost {
    /// For a store file of one session: nothing once the read `gave` it, under the id it always
    /// has.
    pub(crate) fn unless(gave: bool) -> Self {
        if gave {
            Lost::Nothing
        } else {
            Lost::Unknown
        }
    }

    /// The session `id`, and no other.
    pub(crate) fn session(id: String) -> Self {
        Lost::Sessions(BTreeSet::from([id]))
    }

    /// Whether the file may still hold the session `id`, which the read didn't give.
    pub(crate) fn may_hold(&self, id: &str) -> bool {
        match self {
            Lost::Nothing => false,
            Lost::Sessions(ids) => ids.contains(id),
            Lost::Unknown => true,
        }
    }

    pub(crate) fn add(&mut self, more: Lost) {
        match (&mut *self, more) {
            (Lost::Unknown, _) | (_, Lost::Nothing) => {}
            (Lost::Sessions(ids), Lost::Sessions(more)) => ids.extend(more),
            (_, more) => *self = more,
        }
    }
}

/// Receives what an adapter reads from one store file.
pub trait Sink {
    fn session(&mut self, session: Session);
    /// What the adapter couldn't read or didn't understand, and the sessions that cost. When in
    /// doubt, [`Lost::Unknown`].
    fn warning(&mut self, warning: AdapterWarning, lost: Lost);
}

/// A sink that keeps everything, for tests and tools.
#[derive(Debug, Default)]
pub struct Collect {
    pub sessions: Vec<Session>,
    pub warnings: Vec<AdapterWarning>,
    /// What the warnings lost, together.
    pub lost: Lost,
}

impl Sink for Collect {
    fn session(&mut self, session: Session) {
        self.sessions.push(session);
    }
    fn warning(&mut self, warning: AdapterWarning, lost: Lost) {
        self.warnings.push(warning);
        self.lost.add(lost);
    }
}

/// Finds and reads one harness's stores. Adapters only see the injected `Env`.
pub trait Adapter: Sync {
    fn info(&self) -> &'static AdapterInfo;
    /// The store files to read, in a stable order. Folders are listed through `listing`, which
    /// remembers the ones that couldn't be; call it through [`discover`].
    fn discover(&self, env: &Env, listing: &Listing) -> Vec<StoreFile>;
    /// Reads one store file. A parse error skips a record or a session, never the adapter, but
    /// leaves a warning, which says what it [`Lost`]: every other session of the file is given.
    /// When a file next to it that a session needs can't be read, it leaves the session out, with
    /// a [`AdapterWarning::StoreUnreadable`], rather than give part of it.
    fn read(&self, file: &StoreFile, env: &Env, out: &mut dyn Sink);
    /// The other files `read` takes the session of `file` from: those that hold some of its
    /// messages, whether or not they exist, and those that exist and without which, unreadable,
    /// it leaves the session out. None (the default) when a session is all in one file.
    fn beside(&self, _file: &StoreFile) -> Vec<PathBuf> {
        vec![]
    }
    /// Folders a watcher follows recursively for new and changed store files. Empty (the
    /// default) lets the core derive them from the files `discover` finds.
    fn watch_roots(&self, _env: &Env) -> Vec<PathBuf> {
        vec![]
    }
}

static REGISTRY: &[&dyn Adapter] = &[
    &claude_code::ClaudeCode,
    &codex::Codex,
    &antigravity::Antigravity,
    &copilot_cli::CopilotCli,
    &copilot_vscode::CopilotVsCode,
    &grok_build::GrokBuild,
    &vibe::Vibe,
    &cursor::Cursor,
    &devin::Devin,
    &kiro::Kiro,
    &zed::Zed,
    &opencode::OpenCode,
    &aider::Aider,
    &cline::Cline,
    &factory_droid::FactoryDroid,
    &qwen_code::QwenCode,
    &kilo_code::KiloCode,
    &goose::Goose,
    &continue_dev::Continue,
];

/// Reads one store file the way the index does: a SQLite store is read from a snapshot copy
/// made under the index dir and deleted afterwards, never from the live database.
pub fn read_store(adapter: &dyn Adapter, file: &StoreFile, env: &Env, out: &mut dyn Sink) {
    if !file.sqlite {
        return adapter.read(file, env, out);
    }
    match snapshot::Snapshot::take(&file.path, &env.index_dir().join("snapshots")) {
        Ok(snap) => {
            let mut copy = file.clone();
            copy.snapshot = Some(snap.db().to_path_buf());
            adapter.read(&copy, env, out);
        }
        Err(e) => out.warning(
            AdapterWarning::StoreUnreadable {
                path: file.path.clone(),
                why: format!("snapshot copy failed: {e}"),
            },
            Lost::Unknown,
        ),
    }
}

/// Every adapter, in the adapter table's order.
pub fn registry() -> &'static [&'static dyn Adapter] {
    REGISTRY
}
