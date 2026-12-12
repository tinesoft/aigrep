//! The SQLite index: sessions and redacted messages, with an FTS5 `trigram` table over them.
//!
//! The index mirrors the stores. A rescan re-reads only the store files whose rescan key
//! (path, mtime, size) changed, rewrites only the sessions whose content hash changed, and removes
//! the files and sessions the stores no longer hold. Every duplicate copy of a session is kept;
//! the highest-priority one is marked `visible`, and queries see only visible copies.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant, UNIX_EPOCH};

use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};

use crate::adapters::snapshot::sidecar;
use crate::adapters::{read_store, Adapter, AdapterWarning, Collect, StoreFile};
use crate::model::{HarnessId, Session};
use crate::redact::{redact, ruleset_version};
use crate::{Env, Result};

/// Bump on any change to the schema or to what gets indexed (including the redaction ruleset):
/// a mismatch deletes the index and rebuilds it. The index is never migrated.
const SCHEMA_VERSION: i32 = 3;

/// What `PRAGMA user_version` holds: the schema version and the redaction ruleset, so that a
/// change to either rebuilds the index.
fn format_version(schema: i32, ruleset: u32) -> i32 {
    (schema << 20) | (ruleset & 0xF_FFFF) as i32
}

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
    -- the adapter warnings of the last read, as JSON (shown in Sources)
    warnings TEXT NOT NULL DEFAULT '[]',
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
    visible INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX sessions_key ON sessions(harness, sid);
CREATE INDEX sessions_file ON sessions(file);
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
";

/// Progress of a rescan, emitted after each commit. `done` and `total` count store files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IndexProgress {
    pub done: usize,
    pub total: usize,
    pub harness: HarnessId,
}

/// What one rescan did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RescanSummary {
    /// Store files re-read because their rescan key changed (or they are new).
    pub files_read: usize,
    /// Store files skipped because their rescan key is unchanged.
    pub files_unchanged: usize,
    /// Store files that are gone from the stores, removed with their sessions.
    pub files_removed: usize,
    /// Session copies inserted or rewritten because their content hash changed.
    pub sessions_written: usize,
    /// Session copies re-read but left alone because their content hash is unchanged.
    pub sessions_unchanged: usize,
    /// Session copies removed because their file is gone or no longer emits them.
    pub sessions_removed: usize,
}

pub(crate) struct Index {
    pub(crate) conn: Connection,
    path: PathBuf,
}

/// A store file's rescan key: modification time (ns since the epoch) and size.
type Key = (i64, i64);

/// One store file, read by an adapter thread and sent to the writer.
struct FileRead {
    harness: HarnessId,
    file: StoreFile,
    key: Option<Key>,
    sessions: Vec<Session>,
    warnings: Vec<AdapterWarning>,
}

impl Index {
    pub(crate) fn open(dir: &Path) -> Result<Self> {
        fs::create_dir_all(dir)?;
        let path = dir.join("index.db");
        let conn = match Connection::open(&path) {
            Ok(conn) => {
                let version = conn
                    .query_row("PRAGMA user_version", [], |r| r.get::<_, i32>(0))
                    .ok();
                if version == Some(format_version(SCHEMA_VERSION, ruleset_version())) {
                    conn
                } else {
                    drop(conn);
                    create(&path)?
                }
            }
            Err(_) => create(&path)?,
        };
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", true)?;
        Ok(Index { conn, path })
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// Deletes the index and creates an empty one in its place.
    pub(crate) fn reset(&mut self) -> Result<()> {
        let old = std::mem::replace(&mut self.conn, Connection::open_in_memory()?);
        drop(old);
        let dir = self
            .path
            .parent()
            .expect("index file has a dir")
            .to_path_buf();
        *self = Index::open_fresh(&dir)?;
        Ok(())
    }

    fn open_fresh(dir: &Path) -> Result<Self> {
        let path = dir.join("index.db");
        let conn = create(&path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", true)?;
        Ok(Index { conn, path })
    }

    /// Brings the index in step with the stores of `adapters`.
    ///
    /// One scoped thread per adapter reads the changed store files; this thread is the writer and
    /// commits in batches, emitting `IndexProgress` after each commit.
    pub(crate) fn rescan(
        &mut self,
        adapters: &[&dyn Adapter],
        env: &Env,
        on_progress: &mut dyn FnMut(IndexProgress),
    ) -> Result<RescanSummary> {
        let mut summary = RescanSummary::default();
        let mut plans = vec![];
        let mut gone = vec![];
        let mut total = 0;
        for adapter in adapters {
            let harness = adapter.info().id;
            let mut known = self.known_files(harness)?;
            let mut to_read = vec![];
            for file in adapter.discover(env) {
                total += 1;
                let key = rescan_key(&file);
                match known.remove(&path_text(&file.path)) {
                    Some((_, old)) if key == Some(old) => summary.files_unchanged += 1,
                    _ => to_read.push((file, key)),
                }
            }
            gone.extend(known.into_values().map(|(id, _)| (harness, id)));
            plans.push((*adapter, to_read));
        }
        let mut done = summary.files_unchanged;
        let mut last_harness = adapters.first().map(|a| a.info().id);
        let mut touched = HashSet::new();

        let conn = &self.conn;
        conn.execute_batch("BEGIN")?;
        for (harness, file) in gone {
            summary.files_removed += 1;
            summary.sessions_removed += delete_file(conn, harness, file, &mut touched)?;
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
                            file,
                            key,
                            sessions: sink.sessions,
                            warnings: sink.warnings,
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
                    write_file(conn, read, &priorities, &mut summary, &mut touched)?;
                    summary.files_read += 1;
                    done += 1;
                    pending = true;
                }
                if pending
                    && (batch_sessions >= BATCH_SESSIONS || batch_start.elapsed() >= BATCH_TIME)
                {
                    commit(conn, &mut touched)?;
                    conn.execute_batch("BEGIN")?;
                    if let Some(harness) = last_harness {
                        on_progress(IndexProgress {
                            done,
                            total,
                            harness,
                        });
                    }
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
        commit(conn, &mut touched)?;
        let scanned = Utc::now().timestamp_millis();
        for adapter in adapters {
            conn.prepare_cached(
                "INSERT INTO harness_scans (harness, scanned) VALUES (?1, ?2)
                 ON CONFLICT (harness) DO UPDATE SET scanned = excluded.scanned",
            )?
            .execute(params![adapter.info().id.code(), scanned])?;
        }
        if let Some(harness) = last_harness {
            on_progress(IndexProgress {
                done,
                total,
                harness,
            });
        }
        Ok(summary)
    }

    /// path → (row id, rescan key) of every store file indexed for `harness`.
    fn known_files(&self, harness: HarnessId) -> Result<HashMap<String, (i64, Key)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT path, id, mtime, size FROM store_files WHERE harness = ?1")?;
        let rows = stmt.query_map([harness.code()], |r| {
            Ok((r.get(0)?, (r.get(1)?, (r.get(2)?, r.get(3)?))))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

/// Deletes any index file at `path` and creates the schema.
fn create(path: &Path) -> Result<Connection> {
    for suffix in ["", "-wal", "-shm"] {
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
fn rescan_key(file: &StoreFile) -> Option<Key> {
    let mut key = file_key(&file.path)?;
    if file.sqlite {
        if let Some((mtime, size)) = file_key(&sidecar(&file.path, "-wal")) {
            key = (key.0.max(mtime), key.1 + size);
        }
    }
    Some(key)
}

fn file_key(path: &Path) -> Option<Key> {
    let meta = fs::metadata(path).ok()?;
    let mtime = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some((
        i64::try_from(mtime.as_nanos()).ok()?,
        i64::try_from(meta.len()).ok()?,
    ))
}

fn path_text(path: &Path) -> String {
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

/// Marks the best surviving copy of every touched session visible, then commits.
fn commit(conn: &Connection, touched: &mut HashSet<(HarnessId, String)>) -> Result<()> {
    let mut stmt = conn.prepare_cached(
        "UPDATE sessions SET visible = (id = (
             SELECT id FROM sessions WHERE harness = ?1 AND sid = ?2
             ORDER BY priority DESC, updated DESC, id ASC LIMIT 1))
         WHERE harness = ?1 AND sid = ?2",
    )?;
    for (harness, sid) in touched.drain() {
        stmt.execute(params![harness.code(), sid])?;
    }
    drop(stmt);
    conn.execute_batch("COMMIT")?;
    Ok(())
}

/// Removes a store file and its sessions; returns how many sessions went.
fn delete_file(
    conn: &Connection,
    harness: HarnessId,
    file: i64,
    touched: &mut HashSet<(HarnessId, String)>,
) -> Result<usize> {
    let sessions: Vec<(i64, String)> = conn
        .prepare_cached("SELECT id, sid FROM sessions WHERE file = ?1")?
        .query_map([file], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (id, sid) in &sessions {
        delete_session(conn, *id)?;
        touched.insert((harness, sid.clone()));
    }
    conn.execute("DELETE FROM store_files WHERE id = ?1", [file])?;
    Ok(sessions.len())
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

/// Records a re-read store file: rewrites the sessions whose hash changed and removes the
/// sessions the file no longer emits.
fn write_file(
    conn: &Connection,
    read: FileRead,
    priorities: &HashMap<&'static str, u8>,
    summary: &mut RescanSummary,
    touched: &mut HashSet<(HarnessId, String)>,
) -> Result<()> {
    let harness = read.harness;
    let path = path_text(&read.file.path);
    // A file that can't be stat'ed is always re-read.
    let (mtime, size) = read.key.unwrap_or((-1, -1));
    let warnings = serde_json::to_string(&read.warnings).expect("warnings serialise");
    let existing: Option<i64> = conn
        .prepare_cached("SELECT id FROM store_files WHERE harness = ?1 AND path = ?2")?
        .query_row(params![harness.code(), path], |r| r.get(0))
        .optional()?;
    let file = match existing {
        Some(id) => {
            conn.execute(
                "UPDATE store_files SET store = ?2, mtime = ?3, size = ?4, warnings = ?5
                 WHERE id = ?1",
                params![id, read.file.store, mtime, size, warnings],
            )?;
            id
        }
        None => {
            conn.execute(
                "INSERT INTO store_files (harness, path, store, mtime, size, warnings)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![harness.code(), path, read.file.store, mtime, size, warnings],
            )?;
            conn.last_insert_rowid()
        }
    };

    let mut old: HashMap<String, (i64, i64)> = conn
        .prepare_cached("SELECT sid, id, hash FROM sessions WHERE file = ?1")?
        .query_map([file], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?
        .collect::<rusqlite::Result<_>>()?;
    let mut seen = HashSet::new();
    for session in &read.sessions {
        if !seen.insert(session.key.id.clone()) {
            continue;
        }
        let hash = content_hash(session);
        match old.remove(&session.key.id) {
            Some((_, h)) if h == hash => {
                summary.sessions_unchanged += 1;
                continue;
            }
            Some((id, _)) => delete_session(conn, id)?,
            None => {}
        }
        let priority = priorities.get(session.store).copied().unwrap_or(0);
        insert(conn, file, hash, priority, session)?;
        summary.sessions_written += 1;
        touched.insert((harness, session.key.id.clone()));
    }
    for (sid, (id, _)) in old {
        delete_session(conn, id)?;
        summary.sessions_removed += 1;
        touched.insert((harness, sid));
    }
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

fn insert(conn: &Connection, file: i64, hash: i64, priority: u8, s: &Session) -> Result<()> {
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
        s.title.as_deref().map(redact),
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
    for m in &s.messages {
        // Redact before indexing (and before capping): the index never holds a secret.
        let redacted = redact(&m.text);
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
        fts.execute(params![conn.last_insert_rowid(), text])?;
    }
    Ok(())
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
