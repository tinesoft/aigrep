//! The SQLite index: sessions and redacted messages, with an FTS5 `trigram` table over them, and
//! the Semantic model's vectors of user and agent messages.
//!
//! A rescan re-reads only the store files whose rescan key (path, mtime, size) changed and
//! rewrites only the sessions whose content hash changed. Every duplicate copy of a session is
//! kept; the highest-priority one is marked `visible`, and queries see only visible copies.
//!
//! A session no store holds any more is a removed session: kept and marked `removed`, or deleted
//! when `[index] removed = "delete"`. It has one row, always the visible one: the commit that
//! finds a copy still in a store, or a better removed copy, drops the others.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant, UNIX_EPOCH};

use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};

use crate::adapters::snapshot::sidecar;
use crate::adapters::{
    beside, discover, read_store, Adapter, AdapterWarning, Collect, Lost, Missing, StoreFile,
};
use crate::config::{Config, Removed};
use crate::model::{AdapterInfo, HarnessId, Session};
use crate::rebuild::{self, AtStake, Format};
use crate::redact::{redact, ruleset_version};
use crate::{Env, Error, Result};

/// Bump on any change to the schema or to what gets indexed (including the redaction ruleset):
/// a mismatch deletes the index and rebuilds it, once the user agrees to lose the removed
/// sessions it holds. The index is never migrated.
///
/// To count and export those sessions, `rebuild.rs` reads these columns from an index of any
/// schema since 4, the first one released. They are stable: a schema change may add columns, never
/// rename or drop one of these, or change what it holds (ADR 0007).
/// - `sessions`: `id`, `harness`, `sid`, `project`, `branch`, `models`, `started`, `updated`,
///   `visible`, `source_path`, and `removed` (since schema 7)
/// - `messages`: `session`, `idx`, `role`, `ts`, `text`, `lang`, `files`, `truncated`
/// - `store_files`: `harness`, `path`, `mtime`, `size`, and `beside` (since schema 8)
const SCHEMA_VERSION: i32 = 8;

/// The schema that added `sessions.removed`.
pub(crate) const FIRST_SCHEMA_WITH_REMOVED: i32 = 7;
/// The schema that added `store_files.beside`.
pub(crate) const FIRST_SCHEMA_WITH_BESIDE: i32 = 8;

/// What `PRAGMA user_version` holds: the schema version and the redaction ruleset, so that a
/// change to either rebuilds the index.
fn format_version(schema: i32, ruleset: u32) -> i32 {
    (schema << 20) | (ruleset & 0xF_FFFF) as i32
}

/// The schema version in a `PRAGMA user_version`.
pub(crate) fn schema_of(version: i32) -> i32 {
    version >> 20
}

/// The address space each connection may map of the index file.
const MMAP_BYTES: i64 = 1 << 30;
/// The page cache per connection, in KiB.
const CACHE_KIB: i64 = 64 * 1024;

/// Message text is capped per message (bytes, cut on a char boundary).
const TEXT_CAP: usize = 64 * 1024;

/// The writer commits a batch after this long, or after `BATCH_SESSIONS`, whichever comes first.
const BATCH_TIME: Duration = Duration::from_millis(250);
const BATCH_SESSIONS: usize = 500;

const SCHEMA: &str = "
CREATE TABLE store_files (
    id INTEGER PRIMARY KEY,
    harness TEXT NOT NULL,
    path TEXT NOT NULL,
    store TEXT NOT NULL,
    mtime INTEGER NOT NULL,
    size INTEGER NOT NULL,
    -- how many files its session also came from (`Adapter::beside`) were there at the last read
    beside INTEGER NOT NULL,
    -- the adapter warnings of the last read, as JSON (shown in Sources)
    warnings TEXT NOT NULL DEFAULT '[]',
    -- the sessions the last read may have left out, as JSON (`Lost`)
    lost TEXT NOT NULL,
    -- no longer found by a rescan; the row stays while it holds removed sessions
    gone INTEGER NOT NULL DEFAULT 0,
    UNIQUE (harness, path)
);
-- when each harness's stores were last checked (Sources' `indexed`), ms since the epoch
CREATE TABLE harness_scans (
    harness TEXT PRIMARY KEY,
    scanned INTEGER NOT NULL
);
CREATE TABLE sessions (
    id INTEGER PRIMARY KEY,
    file INTEGER NOT NULL REFERENCES store_files(id) ON DELETE CASCADE,
    hash INTEGER NOT NULL,
    priority INTEGER NOT NULL,
    harness TEXT NOT NULL,
    sid TEXT NOT NULL,
    store TEXT NOT NULL,
    source_path TEXT NOT NULL,
    project TEXT,
    title TEXT,
    branch TEXT,
    models TEXT NOT NULL,
    started INTEGER NOT NULL,
    updated INTEGER NOT NULL,
    kind TEXT NOT NULL,
    parent TEXT,
    synthetic_id INTEGER NOT NULL,
    forked_from TEXT,
    imported_from TEXT,
    resume_off TEXT,
    visible INTEGER NOT NULL DEFAULT 0,
    -- no store holds the session any more
    removed INTEGER NOT NULL DEFAULT 0,
    -- the session's messages are the contiguous rows msg_first..=msg_last (empty when last < first),
    -- so a search maps FTS rowids to sessions without reading the messages table
    msg_first INTEGER NOT NULL DEFAULT 0,
    msg_last INTEGER NOT NULL DEFAULT -1
);
CREATE INDEX sessions_key ON sessions(harness, sid);
CREATE INDEX sessions_file ON sessions(file);
CREATE INDEX sessions_removed ON sessions(removed) WHERE removed = 1;
CREATE TABLE messages (
    id INTEGER PRIMARY KEY,
    session INTEGER NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    idx INTEGER NOT NULL,
    role TEXT NOT NULL,
    ts INTEGER,
    model TEXT,
    text TEXT NOT NULL,
    truncated INTEGER NOT NULL,
    lang TEXT,
    files TEXT NOT NULL
);
CREATE INDEX messages_session ON messages(session);
CREATE VIRTUAL TABLE messages_fts USING fts5(
    text, content='messages', content_rowid='id', tokenize='trigram case_sensitive 0'
);
-- one int8 vector per chunk of a user or agent message (chunk 0 until long messages are split),
-- tagged with the Semantic model that made it: value i is `vec[i] as i8 * scale`
CREATE TABLE vectors (
    message INTEGER NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
    chunk INTEGER NOT NULL,
    start INTEGER NOT NULL,
    end INTEGER NOT NULL,
    model TEXT NOT NULL,
    scale REAL NOT NULL,
    vec BLOB NOT NULL,
    PRIMARY KEY (message, chunk)
) WITHOUT ROWID;
";

/// Progress of a rescan, emitted once before the first file is read and after each commit.
/// `done` and `total` count store files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexProgress {
    pub done: usize,
    pub total: usize,
    /// The harness of the file written last (the first adapter's before any is read).
    pub harness: HarnessId,
    /// Session copies in the index after the last commit.
    pub sessions: usize,
    /// Every store the rescan found files in, in adapter-table and store order.
    pub stores: Vec<StoreProgress>,
}

/// One store's share of a rescan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreProgress {
    pub harness: HarnessId,
    /// `StoreDesc::id`.
    pub store: &'static str,
    /// `StoreDesc::label`.
    pub label: &'static str,
    /// Store files found.
    pub files: usize,
    /// Store files unchanged or read so far.
    pub done: usize,
    /// Session copies the index holds from this store after the last commit.
    pub sessions: usize,
}

impl StoreProgress {
    pub fn complete(&self) -> bool {
        self.done >= self.files
    }
}

/// What opening found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndexState {
    /// An index of the current format, opened as is.
    Existing,
    /// No index yet: a first run.
    Created,
    /// An index of another format, deleted and created again.
    Rebuilt,
    /// A damaged index, deleted and created again once the user confirmed.
    StartedOver,
}

/// Which store files a rescan reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reread {
    /// Only those whose rescan key changed.
    Changed,
    /// Every one (sessions whose content hash is unchanged are still left alone).
    All,
}

/// What one rescan did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RescanSummary {
    /// Store files re-read because their rescan key changed (or they are new).
    pub files_read: usize,
    /// Store files skipped because their rescan key is unchanged.
    pub files_unchanged: usize,
    /// Store files the rescan no longer found.
    pub files_removed: usize,
    /// Session copies inserted or rewritten because their content hash changed.
    pub sessions_written: usize,
    /// Session copies re-read but left alone because their content hash is unchanged.
    pub sessions_unchanged: usize,
    /// Sessions newly removed (no store holds them any more) that the index keeps.
    pub sessions_kept: usize,
    /// Session copies deleted from the index: removed sessions under `[index] removed =
    /// "delete"`, and copies superseded by one a store still holds.
    pub sessions_deleted: usize,
    /// Of `sessions_deleted`, the removed sessions earlier rescans had kept, dropped because
    /// `[index] removed` is now `delete`.
    pub kept_sessions_deleted: usize,
    /// Of `sessions_deleted`, the newly removed sessions, under `[index] removed = "delete"`.
    pub lost_sessions_deleted: usize,
    /// Bytes of message text and titles run through redaction.
    pub redacted_bytes: u64,
    /// Time spent redacting them.
    pub redaction_time: Duration,
}

impl RescanSummary {
    /// Redaction throughput in MB (10^6 bytes) per second; 0 when nothing was redacted.
    pub fn redaction_throughput(&self) -> f64 {
        let secs = self.redaction_time.as_secs_f64();
        if secs > 0.0 {
            self.redacted_bytes as f64 / 1e6 / secs
        } else {
            0.0
        }
    }
}

pub(crate) struct Index {
    pub(crate) conn: Connection,
    path: PathBuf,
    pub(crate) state: IndexState,
}

/// A store file's rescan key: modification time (ns since the epoch) and size.
pub(crate) type Key = (i64, i64);

/// A store file the index knows.
struct KnownFile {
    id: i64,
    key: Key,
    /// Not found by the last rescan that looked for it.
    gone: bool,
}

/// One store file, read by an adapter thread and sent to the writer.
struct FileRead {
    harness: HarnessId,
    file: StoreFile,
    key: Option<Key>,
    /// How many files beside it were there.
    beside: usize,
    sessions: Vec<Session>,
    warnings: Vec<AdapterWarning>,
    /// The sessions it may hold besides `sessions`.
    lost: Lost,
}

impl FileRead {
    /// Whether something couldn't be read, which can pass without the file changing (a
    /// permission).
    fn failed(&self) -> bool {
        let unreadable = |w: &AdapterWarning| matches!(w, AdapterWarning::StoreUnreadable { .. });
        self.warnings.iter().any(unreadable)
    }
}

impl Index {
    /// Opens the index `env` locates, creating it, or replacing one of another format, or a damaged
    /// one. When that would drop sessions for good, or nobody can tell, it takes that the user
    /// `agreed` to lose them: else [`crate::Error::WouldDropRemoved`], and its files stay
    /// byte-identical.
    pub(crate) fn open(
        env: &Env,
        adapters: &[&dyn Adapter],
        agreed: Option<&AtStake>,
    ) -> Result<Self> {
        fs::create_dir_all(env.index_dir())?;
        let path = env.index_path();
        let agreed = |now: &AtStake| agreed.is_some_and(|agreed| agreed.covers(now));
        let version = match Format::of(&path)? {
            // An empty file is one a stopped aigrep had only begun.
            Format::Missing | Format::Empty => return Self::create(path, IndexState::Created),
            Format::Version(version) => version,
            Format::Unknown => {
                let at_stake = AtStake::Unreadable("not a SQLite file".into());
                if agreed(&at_stake) {
                    return Self::create(path, IndexState::StartedOver);
                }
                return Err(Error::WouldDropRemoved(at_stake));
            }
        };
        if version != format_version(SCHEMA_VERSION, ruleset_version()) {
            let state = match rebuild::check_other_format(&path, env, adapters) {
                Err(Error::WouldDropRemoved(now)) if agreed(&now) => match now {
                    AtStake::Sessions(_) => IndexState::Rebuilt,
                    AtStake::Unreadable(_) => IndexState::StartedOver,
                },
                checked => checked.map(|()| IndexState::Rebuilt)?,
            };
            return Self::create(path, state);
        }
        let opened = Connection::open(&path)
            .map_err(Error::from)
            .and_then(|conn| setup(&conn).map(|()| conn))
            .map_err(rebuild::damaged);
        match opened {
            Ok(conn) => Ok(Index {
                conn,
                path,
                state: IndexState::Existing,
            }),
            Err(Error::WouldDropRemoved(now)) if agreed(&now) => {
                Self::create(path, IndexState::StartedOver)
            }
            Err(e) => Err(e),
        }
    }

    /// An empty index at `path`, in place of any file there.
    fn create(path: PathBuf, state: IndexState) -> Result<Self> {
        let conn = create(&path)?;
        setup(&conn)?;
        Ok(Index { conn, path, state })
    }

    /// Another connection on the same index, for reading while a rescan writes.
    pub(crate) fn reader(&self) -> Result<Self> {
        let conn = Connection::open(&self.path)?;
        setup(&conn)?;
        conn.pragma_update(None, "query_only", true)?;
        Ok(Index {
            conn,
            path: self.path.clone(),
            state: IndexState::Existing,
        })
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// Deletes the index, removed sessions included, and creates an empty one in its place. The
    /// caller has checked or confirmed that.
    pub(crate) fn reset(&mut self) -> Result<()> {
        // Closed first: Windows doesn't delete an open file.
        self.conn = Connection::open_in_memory()?;
        *self = Self::create(self.path.clone(), IndexState::Created)?;
        Ok(())
    }

    /// Brings the index in step with the stores of `adapters`.
    ///
    /// One scoped thread per adapter reads the changed store files; this thread is the writer and
    /// commits in batches, emitting `IndexProgress` after each commit. A failed rescan rolls back
    /// its open batch, so the next one can start.
    pub(crate) fn rescan(
        &mut self,
        adapters: &[&dyn Adapter],
        env: &Env,
        reread: Reread,
        on_progress: &mut dyn FnMut(IndexProgress),
    ) -> Result<RescanSummary> {
        let outcome = self.rescan_batches(adapters, env, reread, on_progress);
        if outcome.is_err() && !self.conn.is_autocommit() {
            let _ = self.conn.execute_batch("ROLLBACK");
        }
        outcome
    }

    fn rescan_batches(
        &mut self,
        adapters: &[&dyn Adapter],
        env: &Env,
        reread: Reread,
        on_progress: &mut dyn FnMut(IndexProgress),
    ) -> Result<RescanSummary> {
        let mut writer = Writer {
            conn: &self.conn,
            removed: Config::read(env).index.removed,
            lost: HashSet::new(),
            touched: HashSet::new(),
            summary: RescanSummary::default(),
        };
        let mut plans = vec![];
        let mut missing = vec![];
        let mut total = 0;
        let mut stores = Stores::default();
        for adapter in adapters {
            let info = adapter.info();
            let harness = info.id;
            let mut known = self.known_files(harness)?;
            let mut to_read = vec![];
            let mut found = discover(*adapter, env);
            for file in std::mem::take(&mut found.files) {
                total += 1;
                let key = rescan_key(&file);
                let i = stores.find_or_add(info, file.store);
                stores.list[i].files += 1;
                match known.remove(&path_text(&file.path)) {
                    Some(old) if key == Some(old.key) && !old.gone && reread == Reread::Changed => {
                        writer.summary.files_unchanged += 1;
                        stores.list[i].done += 1;
                    }
                    _ => to_read.push((file, key)),
                }
            }
            for (path, file) in known.into_iter().filter(|(_, f)| !f.gone) {
                missing.push((harness, file.id, found.missing(Path::new(&path))));
            }
            plans.push((*adapter, to_read));
        }
        let mut done = writer.summary.files_unchanged;
        let mut last_harness = adapters.first().map(|a| a.info().id);

        let conn = &self.conn;
        let mut progress = |done: usize, harness: Option<HarnessId>, stores: &mut Stores| {
            let Some(harness) = harness else {
                return Ok(());
            };
            let sessions = stores.count_sessions(conn)?;
            on_progress(IndexProgress {
                done,
                total,
                harness,
                sessions,
                stores: stores.list.clone(),
            });
            Ok::<_, crate::Error>(())
        };
        progress(done, last_harness, &mut stores)?;
        conn.execute_batch("BEGIN")?;
        if writer.removed == Removed::Delete {
            let dropped = delete_removed(conn)?;
            writer.summary.kept_sessions_deleted = dropped;
            writer.summary.sessions_deleted += dropped;
        }
        let mut replaced = vec![];
        for (harness, file, why) in missing {
            match why {
                Missing::Gone => writer.lose_file(harness, file)?,
                Missing::LeftOut => writer.leave_out_file(harness, file)?,
                // Once the file read in its place is.
                Missing::Replaced(by) => replaced.push((harness, file, by)),
                Missing::Unknown => {}
            }
        }

        let (tx, rx) = mpsc::channel::<FileRead>();
        let result = thread::scope(|scope| -> Result<()> {
            for (adapter, files) in plans {
                if files.is_empty() {
                    continue;
                }
                let tx = tx.clone();
                scope.spawn(move || {
                    let harness = adapter.info().id;
                    for (file, key) in files {
                        let mut sink = Collect::default();
                        read_store(adapter, &file, env, &mut sink);
                        let read = FileRead {
                            harness,
                            beside: beside::count(adapter, &file),
                            file,
                            key,
                            sessions: sink.sessions,
                            warnings: sink.warnings,
                            lost: sink.lost,
                        };
                        if tx.send(read).is_err() {
                            return;
                        }
                    }
                });
            }
            drop(tx);

            let mut batch_start = Instant::now();
            let mut batch_sessions = 0;
            let mut pending = false;
            loop {
                let wait = BATCH_TIME.saturating_sub(batch_start.elapsed());
                let next = match rx.recv_timeout(wait) {
                    Ok(read) => Some(read),
                    Err(mpsc::RecvTimeoutError::Timeout) => None,
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                };
                if let Some(read) = next {
                    let priorities = priorities(adapters, read.harness);
                    batch_sessions += read.sessions.len();
                    last_harness = Some(read.harness);
                    let i = stores.find(read.harness, read.file.store);
                    writer.write_file(read, &priorities)?;
                    if let Some(i) = i {
                        stores.list[i].done += 1;
                    }
                    writer.summary.files_read += 1;
                    done += 1;
                    pending = true;
                }
                if pending
                    && (batch_sessions >= BATCH_SESSIONS || batch_start.elapsed() >= BATCH_TIME)
                {
                    writer.commit()?;
                    progress(done, last_harness, &mut stores)?;
                    conn.execute_batch("BEGIN")?;
                    pending = false;
                    batch_sessions = 0;
                    batch_start = Instant::now();
                } else if !pending {
                    batch_start = Instant::now();
                }
            }
            Ok(())
        });
        if let Err(e) = result {
            let _ = conn.execute_batch("ROLLBACK");
            return Err(e);
        }
        for (harness, file, by) in replaced {
            writer.replace_file(harness, file, &by)?;
        }
        writer.commit()?;
        delete_empty_gone_files(conn)?;
        let summary = writer.finish()?;
        let scanned = Utc::now().timestamp_millis();
        for adapter in adapters {
            conn.prepare_cached(
                "INSERT INTO harness_scans (harness, scanned) VALUES (?1, ?2)
                 ON CONFLICT (harness) DO UPDATE SET scanned = excluded.scanned",
            )?
            .execute(params![adapter.info().id.code(), scanned])?;
        }
        progress(done, last_harness, &mut stores)?;
        Ok(summary)
    }

    /// Deletes every removed session, and the rows of the gone store files that held them.
    /// Returns how many sessions went.
    pub(crate) fn prune_removed(&mut self) -> Result<usize> {
        let tx = self.conn.transaction()?;
        let n = delete_removed(&tx)?;
        delete_empty_gone_files(&tx)?;
        tx.commit()?;
        Ok(n)
    }

    /// Every store file indexed for `harness`, by path.
    fn known_files(&self, harness: HarnessId) -> Result<HashMap<String, KnownFile>> {
        let mut stmt = self
            .conn
            .prepare("SELECT path, id, mtime, size, gone FROM store_files WHERE harness = ?1")?;
        let rows = stmt.query_map([harness.code()], |r| {
            let file = KnownFile {
                id: r.get(1)?,
                key: (r.get(2)?, r.get(3)?),
                gone: r.get(4)?,
            };
            Ok((r.get(0)?, file))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

fn setup(conn: &Connection) -> Result<()> {
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "foreign_keys", true)?;
    conn.busy_timeout(Duration::from_secs(5))?;
    // Searches read large parts of the FTS index: map it rather than copy it page by page, and
    // keep more of it cached between keystrokes.
    conn.pragma_update(None, "mmap_size", MMAP_BYTES)?;
    conn.pragma_update(None, "cache_size", -CACHE_KIB)?;
    Ok(())
}

/// The stores a rescan found, for [`IndexProgress`].
#[derive(Default)]
struct Stores {
    list: Vec<StoreProgress>,
}

impl Stores {
    fn find(&self, harness: HarnessId, store: &str) -> Option<usize> {
        self.list
            .iter()
            .position(|s| s.harness == harness && s.store == store)
    }

    fn find_or_add(&mut self, info: &'static AdapterInfo, store: &'static str) -> usize {
        if let Some(i) = self.find(info.id, store) {
            return i;
        }
        let label = info
            .stores
            .iter()
            .find(|d| d.id == store)
            .map_or(store, |d| d.label);
        self.list.push(StoreProgress {
            harness: info.id,
            store,
            label,
            files: 0,
            done: 0,
            sessions: 0,
        });
        self.list.len() - 1
    }

    /// Refreshes each store's session count; returns the index's total.
    fn count_sessions(&mut self, conn: &Connection) -> Result<usize> {
        let mut stmt = conn.prepare_cached(
            "SELECT f.harness, f.store, count(*) FROM sessions s
             JOIN store_files f ON f.id = s.file GROUP BY f.harness, f.store",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
            ))
        })?;
        let mut total = 0;
        for s in &mut self.list {
            s.sessions = 0;
        }
        for row in rows {
            let (harness, store, n) = row?;
            total += n as usize;
            if let Some(s) = self
                .list
                .iter_mut()
                .find(|s| s.harness.code() == harness && s.store == store)
            {
                s.sessions = n as usize;
            }
        }
        Ok(total)
    }
}

/// Deletes any index file at `path` and creates the schema.
fn create(path: &Path) -> Result<Connection> {
    for suffix in ["", "-wal", "-shm", "-journal"] {
        let mut file = path.as_os_str().to_owned();
        file.push(suffix);
        match fs::remove_file(&file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
    }
    let conn = Connection::open(path)?;
    conn.execute_batch(SCHEMA)?;
    conn.pragma_update(
        None,
        "user_version",
        format_version(SCHEMA_VERSION, ruleset_version()),
    )?;
    Ok(conn)
}

/// The file's own (mtime, size). A SQLite store's key also covers its `-wal` file, where the
/// latest rows sit until a checkpoint: the newest mtime and the summed sizes.
pub(crate) fn rescan_key(file: &StoreFile) -> Option<Key> {
    let mut key = file_key(&file.path)?;
    if file.sqlite {
        if let Some((mtime, size)) = file_key(&sidecar(&file.path, "-wal")) {
            key = (key.0.max(mtime), key.1 + size);
        }
    }
    Some(key)
}

pub(crate) fn file_key(path: &Path) -> Option<Key> {
    let meta = fs::metadata(path).ok()?;
    let mtime = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some((
        i64::try_from(mtime.as_nanos()).ok()?,
        i64::try_from(meta.len()).ok()?,
    ))
}

pub(crate) fn path_text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// Store id → priority, for one harness.
fn priorities(adapters: &[&dyn Adapter], harness: HarnessId) -> HashMap<&'static str, u8> {
    adapters
        .iter()
        .filter(|a| a.info().id == harness)
        .flat_map(|a| a.info().stores)
        .map(|s| (s.id, s.priority))
        .collect()
}

/// What a rescan writes to the index, and what it keeps track of from one store file to the next.
struct Writer<'c> {
    conn: &'c Connection,
    /// `[index] removed`: what to do with the sessions no store holds any more.
    removed: Removed,
    /// Every session a store file no longer holds; a file read later may.
    lost: HashSet<(HarnessId, String)>,
    /// The sessions with a copy written or gone since the last commit.
    touched: HashSet<(HarnessId, String)>,
    summary: RescanSummary,
}

impl Writer<'_> {
    /// Marks the best copy of every touched session visible (one a store still holds wins),
    /// drops its other removed copies, then commits.
    fn commit(&mut self) -> Result<()> {
        let mut stmt = self.conn.prepare_cached(
            "UPDATE sessions SET visible = (id = (
                 SELECT id FROM sessions WHERE harness = ?1 AND sid = ?2
                 ORDER BY removed ASC, priority DESC, updated DESC, id ASC LIMIT 1))
             WHERE harness = ?1 AND sid = ?2",
        )?;
        let mut superseded = self.conn.prepare_cached(
            "SELECT id FROM sessions
             WHERE harness = ?1 AND sid = ?2 AND removed = 1 AND visible = 0",
        )?;
        for (harness, sid) in self.touched.drain() {
            stmt.execute(params![harness.code(), sid])?;
            let copies: Vec<i64> = superseded
                .query_map(params![harness.code(), sid], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            for id in copies {
                delete_session(self.conn, id)?;
                self.summary.sessions_deleted += 1;
            }
        }
        self.conn.execute_batch("COMMIT")?;
        Ok(())
    }

    /// The summary, once everything is committed: only then is it known which of the sessions a
    /// file lost no other file holds.
    fn finish(mut self) -> Result<RescanSummary> {
        let mut stmt = self
            .conn
            .prepare_cached("SELECT MIN(removed) FROM sessions WHERE harness = ?1 AND sid = ?2")?;
        for (harness, sid) in &self.lost {
            match stmt.query_row(params![harness.code(), sid], |r| r.get(0))? {
                Some(true) => self.summary.sessions_kept += 1,
                Some(false) => {}
                None => self.summary.lost_sessions_deleted += 1,
            }
        }
        Ok(self.summary)
    }

    /// Records that a store file is gone: its sessions are removed ones.
    fn lose_file(&mut self, harness: HarnessId, file: i64) -> Result<()> {
        self.lose_sessions(harness, copies_in(self.conn, file)?, &Lost::Nothing)?;
        self.forget_file(file)
    }

    /// Records that the harness reads the store file at `by` instead of `file`: the sessions of
    /// `file` are removed ones, except those the last read of `by`, in this rescan or an earlier
    /// one, may have left out.
    fn replace_file(&mut self, harness: HarnessId, file: i64, by: &Path) -> Result<()> {
        let lost: Option<String> = self
            .conn
            .prepare_cached("SELECT lost FROM store_files WHERE harness = ?1 AND path = ?2")?
            .query_row(params![harness.code(), path_text(by)], |r| r.get(0))
            .optional()?;
        let lost = lost.and_then(|l| serde_json::from_str(&l).ok());
        let copies = copies_in(self.conn, file)?;
        if self.lose_sessions(harness, copies, &lost.unwrap_or(Lost::Unknown))? {
            return Ok(());
        }
        self.forget_file(file)
    }

    /// Records that a store file no longer gives `copies`: they are removed ones, except those it
    /// `lost`, which stay as they are. Whether any does.
    fn lose_sessions(
        &mut self,
        harness: HarnessId,
        copies: HashMap<String, SessionCopy>,
        lost: &Lost,
    ) -> Result<bool> {
        let mut stay = false;
        for (sid, copy) in copies {
            if copy.removed {
                continue;
            }
            if lost.may_hold(&sid) {
                stay = true;
            } else {
                self.lose_session(harness, sid, &copy)?;
            }
        }
        Ok(stay)
    }

    /// Records that the user's settings leave out a store file that still exists: its sessions
    /// leave the index, except those already removed.
    fn leave_out_file(&mut self, harness: HarnessId, file: i64) -> Result<()> {
        for (sid, copy) in copies_in(self.conn, file)? {
            if !copy.removed {
                delete_session(self.conn, copy.id)?;
                self.summary.sessions_deleted += 1;
                self.touched.insert((harness, sid));
            }
        }
        self.forget_file(file)
    }

    fn forget_file(&mut self, file: i64) -> Result<()> {
        self.summary.files_removed += 1;
        self.conn
            .prepare_cached("UPDATE store_files SET gone = 1 WHERE id = ?1")?
            .execute([file])?;
        Ok(())
    }

    /// Marks a session copy its store no longer holds as removed, or deletes it under `[index]
    /// removed = "delete"`.
    fn lose_session(&mut self, harness: HarnessId, sid: String, copy: &SessionCopy) -> Result<()> {
        if self.removed == Removed::Delete {
            delete_session(self.conn, copy.id)?;
            self.summary.sessions_deleted += 1;
        } else {
            self.conn
                .prepare_cached("UPDATE sessions SET removed = 1 WHERE id = ?1")?
                .execute([copy.id])?;
        }
        self.lost.insert((harness, sid.clone()));
        self.touched.insert((harness, sid));
        Ok(())
    }

    /// Records a re-read store file: rewrites the sessions whose hash changed, and the sessions the
    /// file no longer gives are removed ones. Those the read may have left out stay as they are,
    /// and the next rescan reads the file again.
    fn write_file(&mut self, read: FileRead, priorities: &HashMap<&'static str, u8>) -> Result<()> {
        let conn = self.conn;
        let harness = read.harness;
        let path = path_text(&read.file.path);
        // A file that can't be stat'ed is always re-read.
        let (mtime, size) = read.key.unwrap_or((-1, -1));
        let warnings = serde_json::to_string(&read.warnings).expect("warnings serialise");
        let lost = serde_json::to_string(&read.lost).expect("session ids serialise");
        let beside = read.beside as i64;
        let existing: Option<i64> = conn
            .prepare_cached("SELECT id FROM store_files WHERE harness = ?1 AND path = ?2")?
            .query_row(params![harness.code(), path], |r| r.get(0))
            .optional()?;
        let file = match existing {
            Some(id) => {
                conn.execute(
                    "UPDATE store_files SET store = ?2, mtime = ?3, size = ?4, warnings = ?5,
                     lost = ?6, beside = ?7, gone = 0
                     WHERE id = ?1",
                    params![id, read.file.store, mtime, size, warnings, lost, beside],
                )?;
                id
            }
            None => {
                conn.execute(
                    "INSERT INTO store_files (harness, path, store, mtime, size, warnings, lost, beside)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![
                        harness.code(),
                        path,
                        read.file.store,
                        mtime,
                        size,
                        warnings,
                        lost,
                        beside
                    ],
                )?;
                conn.last_insert_rowid()
            }
        };

        let mut old = copies_in(conn, file)?;
        let mut seen = HashSet::new();
        for session in &read.sessions {
            if !seen.insert(session.key.id.clone()) {
                continue;
            }
            let hash = content_hash(session);
            match old.remove(&session.key.id) {
                Some(copy) if copy.hash == hash => {
                    self.summary.sessions_unchanged += 1;
                    if copy.removed {
                        conn.prepare_cached("UPDATE sessions SET removed = 0 WHERE id = ?1")?
                            .execute([copy.id])?;
                        self.touched.insert((harness, session.key.id.clone()));
                    }
                    continue;
                }
                Some(copy) => delete_session(conn, copy.id)?,
                None => {}
            }
            let priority = priorities.get(session.store).copied().unwrap_or(0);
            insert(conn, file, hash, priority, session, &mut self.summary)?;
            self.summary.sessions_written += 1;
            self.touched.insert((harness, session.key.id.clone()));
        }
        // Read again next time, even unchanged, when that can give a session: one that stays, or
        // one it may hold because something couldn't be read.
        if self.lose_sessions(harness, old, &read.lost)? || read.failed() {
            conn.prepare_cached("UPDATE store_files SET mtime = -1 WHERE id = ?1")?
                .execute([file])?;
        }
        Ok(())
    }
}

/// A session copy as the index holds it.
struct SessionCopy {
    id: i64,
    hash: i64,
    removed: bool,
}

/// The session copies of one store file, by session id.
fn copies_in(conn: &Connection, file: i64) -> Result<HashMap<String, SessionCopy>> {
    Ok(conn
        .prepare_cached("SELECT sid, id, hash, removed FROM sessions WHERE file = ?1")?
        .query_map([file], |r| {
            let copy = SessionCopy {
                id: r.get(1)?,
                hash: r.get(2)?,
                removed: r.get(3)?,
            };
            Ok((r.get(0)?, copy))
        })?
        .collect::<rusqlite::Result<_>>()?)
}

pub(crate) fn removed_count(conn: &Connection) -> Result<usize> {
    let n: i64 = conn.query_row("SELECT COUNT(*) FROM sessions WHERE removed = 1", [], |r| {
        r.get(0)
    })?;
    Ok(n as usize)
}

/// Deletes every removed session; returns how many.
fn delete_removed(conn: &Connection) -> Result<usize> {
    let ids: Vec<i64> = conn
        .prepare("SELECT id FROM sessions WHERE removed = 1")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for id in &ids {
        delete_session(conn, *id)?;
    }
    Ok(ids.len())
}

/// Forgets the gone store files that hold no removed session (any more).
fn delete_empty_gone_files(conn: &Connection) -> Result<()> {
    conn.execute(
        "DELETE FROM store_files WHERE gone = 1
         AND NOT EXISTS (SELECT 1 FROM sessions s WHERE s.file = store_files.id)",
        [],
    )?;
    Ok(())
}

fn delete_session(conn: &Connection, id: i64) -> Result<()> {
    conn.prepare_cached(
        "INSERT INTO messages_fts (messages_fts, rowid, text)
         SELECT 'delete', id, text FROM messages WHERE session = ?1",
    )?
    .execute([id])?;
    conn.prepare_cached("DELETE FROM sessions WHERE id = ?1")?
        .execute([id])?;
    Ok(())
}

/// FNV-1a over the session's JSON form: stable across runs and Rust versions.
fn content_hash(session: &Session) -> i64 {
    let bytes = serde_json::to_vec(session).expect("sessions serialise");
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h as i64
}

fn millis(t: DateTime<Utc>) -> i64 {
    t.timestamp_millis()
}

fn insert(
    conn: &Connection,
    file: i64,
    hash: i64,
    priority: u8,
    s: &Session,
    summary: &mut RescanSummary,
) -> Result<()> {
    let mut timed_redact = |text: &str| {
        let at = Instant::now();
        let out = redact(text).into_owned();
        summary.redaction_time += at.elapsed();
        summary.redacted_bytes += text.len() as u64;
        out
    };
    let title = s.title.as_deref().map(&mut timed_redact);
    let key = |k: &Option<crate::SessionKey>| k.as_ref().map(|k| k.id.clone());
    conn.prepare_cached(
        "INSERT INTO sessions (file, hash, priority, harness, sid, store, source_path, project,
            title, branch, models, started, updated, kind, parent, synthetic_id, forked_from,
            imported_from, resume_off)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18,
            ?19)",
    )?
    .execute(params![
        file,
        hash,
        priority,
        s.key.harness.code(),
        s.key.id,
        s.store,
        s.source_path.to_string_lossy(),
        s.project.as_ref().map(|p| p.to_string_lossy().into_owned()),
        title,
        s.branch,
        serde_json::to_string(&s.models).expect("strings serialise"),
        millis(s.started),
        millis(s.updated),
        s.kind.name(),
        key(&s.parent),
        s.synthetic_id,
        key(&s.forked_from),
        key(&s.imported_from),
        s.resume_off,
    ])?;
    let session = conn.last_insert_rowid();
    let mut msg = conn.prepare_cached(
        "INSERT INTO messages (session, idx, role, ts, model, text, truncated, lang, files)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
    )?;
    let mut fts = conn.prepare_cached("INSERT INTO messages_fts (rowid, text) VALUES (?1, ?2)")?;
    let (mut first, mut last) = (None, None);
    for m in &s.messages {
        // Redact before indexing (and before capping): the index never holds a secret.
        let redacted = timed_redact(&m.text);
        let text = cap(&redacted);
        msg.execute(params![
            session,
            m.idx,
            m.role.name(),
            m.ts.map(millis),
            m.model,
            text,
            text.len() < redacted.len(),
            m.lang,
            serde_json::to_string(&m.files).expect("paths serialise"),
        ])?;
        let row = conn.last_insert_rowid();
        fts.execute(params![row, text])?;
        // One writer inserts a session's messages back to back, so their rows are contiguous.
        first.get_or_insert(row);
        debug_assert!(last.is_none_or(|l| l + 1 == row));
        last = Some(row);
    }
    if let (Some(first), Some(last)) = (first, last) {
        conn.prepare_cached("UPDATE sessions SET msg_first = ?2, msg_last = ?3 WHERE id = ?1")?
            .execute(params![session, first, last])?;
    }
    Ok(())
}

/// (messages with a vector from `model`, messages that should have one, bytes of those
/// vectors), over the user and agent messages of visible sessions.
pub(crate) fn semantic_counts(conn: &Connection, model: &str) -> Result<(usize, usize, u64)> {
    let (embedded, total): (i64, i64) = conn.query_row(
        "SELECT COUNT(*) FILTER (WHERE EXISTS
                    (SELECT 1 FROM vectors v WHERE v.message = m.id AND v.model = ?1)),
                COUNT(*)
         FROM messages m JOIN sessions s ON s.id = m.session
         WHERE s.visible = 1 AND m.role IN ('user', 'agent')",
        [model],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let bytes: i64 = conn.query_row(
        "SELECT COALESCE(SUM(LENGTH(vec)), 0) FROM vectors WHERE model = ?1",
        [model],
        |r| r.get(0),
    )?;
    Ok((embedded as usize, total as usize, bytes as u64))
}

/// Deletes every vector, of every model.
pub(crate) fn delete_vectors(conn: &Connection) -> Result<()> {
    conn.execute("DELETE FROM vectors", [])?;
    Ok(())
}

/// Gives every user and agent message of the visible sessions a vector from `vectorizer`, in
/// batches committed one by one, after deleting the vectors another model made. The text is the
/// index's, so already redacted. Reports (done, total) after each batch; returns how many
/// messages were embedded.
pub(crate) fn embed_missing(
    conn: &Connection,
    vectorizer: &dyn crate::semantic::Vectorizer,
    limit: Option<usize>,
    on_progress: &mut dyn FnMut(usize, usize),
) -> Result<usize> {
    conn.execute("DELETE FROM vectors WHERE model != ?1", [vectorizer.id()])?;
    let todo: Vec<i64> = conn
        .prepare(
            "SELECT m.id FROM messages m JOIN sessions s ON s.id = m.session
             WHERE s.visible = 1 AND m.role IN ('user', 'agent')
             AND NOT EXISTS (SELECT 1 FROM vectors v WHERE v.message = m.id)
             ORDER BY m.id LIMIT ?1",
        )?
        .query_map([limit.map_or(-1, |n| n as i64)], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut read = conn.prepare_cached("SELECT text FROM messages WHERE id = ?1")?;
    let mut insert = conn.prepare_cached(
        "INSERT OR REPLACE INTO vectors (message, chunk, start, end, model, scale, vec)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
    )?;
    let prefix = vectorizer.passage_prefix();
    let mut done = 0;
    for batch in todo.chunks(crate::semantic::BATCH) {
        // (message, chunk number, byte range, prefixed chunk text) for every chunk.
        let mut chunks = vec![];
        for id in batch {
            let text: String = read.query_row([id], |r| r.get(0))?;
            for (i, range) in vectorizer.chunks(&text)?.into_iter().enumerate() {
                let passage = format!("{prefix}{}", &text[range.clone()]);
                chunks.push((*id, i as i64, range, passage));
            }
        }
        let mut vectors = Vec::with_capacity(chunks.len());
        for group in chunks.chunks(crate::semantic::BATCH) {
            let refs: Vec<&str> = group.iter().map(|c| c.3.as_str()).collect();
            vectors.extend(vectorizer.embed(&refs)?);
        }
        conn.execute_batch("BEGIN")?;
        for ((id, i, range, _), v) in chunks.iter().zip(&vectors) {
            let (scale, q) = crate::semantic::quantize(v);
            let row = params![
                id,
                i,
                range.start as i64,
                range.end as i64,
                vectorizer.id(),
                scale,
                q
            ];
            if let Err(e) = insert.execute(row) {
                let _ = conn.execute_batch("ROLLBACK");
                return Err(e.into());
            }
        }
        conn.execute_batch("COMMIT")?;
        done += batch.len();
        on_progress(done, todo.len());
    }
    Ok(done)
}

fn cap(text: &str) -> &str {
    if text.len() <= TEXT_CAP {
        return text;
    }
    let mut end = TEXT_CAP;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ruleset_change_changes_the_format_version() {
        assert_ne!(format_version(1, 0xA1B2C), format_version(1, 0xA1B2D));
        assert_ne!(format_version(1, 7), format_version(2, 7));
        assert!(format_version(1, u32::MAX) > 0);
    }
}
