//! The SQLite index: sessions and redacted messages, with an FTS5 `trigram` table over them.
//!
//! For now every rescan rebuilds the index from scratch. Incremental rescans come later.

use std::fs;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use rusqlite::{params, Connection};

use crate::adapters::{registry, Collect};
use crate::model::{HarnessId, Session};
use crate::{Env, Result};

/// Bump on any change to the schema or to what gets indexed: a mismatch rebuilds the index.
const SCHEMA_VERSION: i32 = 1;

/// Indexed text is capped per message (bytes, cut on a char boundary).
const FTS_CAP: usize = 64 * 1024;

const SCHEMA: &str = "
CREATE TABLE sessions (
    id INTEGER PRIMARY KEY,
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
    visible INTEGER NOT NULL DEFAULT 1
);
CREATE INDEX sessions_harness ON sessions(harness);
CREATE TABLE messages (
    id INTEGER PRIMARY KEY,
    session INTEGER NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    idx INTEGER NOT NULL,
    role TEXT NOT NULL,
    ts INTEGER,
    model TEXT,
    text TEXT NOT NULL,
    lang TEXT,
    files TEXT NOT NULL
);
CREATE INDEX messages_session ON messages(session);
CREATE VIRTUAL TABLE messages_fts USING fts5(
    text, content='messages', content_rowid='id', tokenize='trigram case_sensitive 0'
);
";

/// Progress of a rescan, emitted after each commit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IndexProgress {
    pub done: usize,
    pub total: usize,
    pub harness: HarnessId,
}

pub(crate) struct Index {
    pub(crate) conn: Connection,
    path: PathBuf,
}

impl Index {
    pub(crate) fn open(dir: &Path) -> Result<Self> {
        fs::create_dir_all(dir)?;
        let path = dir.join("index.db");
        let mut conn = Connection::open(&path)?;
        let version: i32 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version != SCHEMA_VERSION {
            drop(conn);
            for suffix in ["", "-wal", "-shm"] {
                let mut file = path.clone().into_os_string();
                file.push(suffix);
                let _ = fs::remove_file(file);
            }
            conn = Connection::open(&path)?;
            conn.execute_batch(SCHEMA)?;
            conn.pragma_update(None, "user_version", SCHEMA_VERSION)?;
        }
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", true)?;
        Ok(Index { conn, path })
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// Re-reads every store of every adapter and replaces each harness's sessions.
    pub(crate) fn rescan(
        &mut self,
        env: &Env,
        on_progress: &mut dyn FnMut(IndexProgress),
    ) -> Result<()> {
        let plan: Vec<_> = registry().iter().map(|a| (*a, a.discover(env))).collect();
        let total = plan.iter().map(|(_, files)| files.len()).sum();
        let mut done = 0;
        for (adapter, files) in plan {
            let mut sink = Collect::default();
            for file in &files {
                adapter.read(file, env, &mut sink);
            }
            done += files.len();
            let harness = adapter.info().id;
            let tx = self.conn.transaction()?;
            tx.execute(
                "DELETE FROM messages_fts WHERE rowid IN
                 (SELECT m.id FROM messages m JOIN sessions s ON s.id = m.session WHERE s.harness = ?1)",
                [harness.code()],
            )?;
            tx.execute("DELETE FROM sessions WHERE harness = ?1", [harness.code()])?;
            for session in &sink.sessions {
                insert(&tx, session)?;
            }
            tx.commit()?;
            on_progress(IndexProgress {
                done,
                total,
                harness,
            });
        }
        Ok(())
    }
}

fn millis(t: DateTime<Utc>) -> i64 {
    t.timestamp_millis()
}

fn insert(tx: &rusqlite::Transaction, s: &Session) -> Result<()> {
    let key = |k: &Option<crate::SessionKey>| k.as_ref().map(|k| k.id.clone());
    tx.execute(
        "INSERT INTO sessions (harness, sid, store, source_path, project, title, branch, models,
            started, updated, kind, parent, synthetic_id, forked_from, imported_from, resume_off)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
        params![
            s.key.harness.code(),
            s.key.id,
            s.store,
            s.source_path.to_string_lossy(),
            s.project.as_ref().map(|p| p.to_string_lossy().into_owned()),
            s.title,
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
        ],
    )?;
    let session = tx.last_insert_rowid();
    let mut msg = tx.prepare_cached(
        "INSERT INTO messages (session, idx, role, ts, model, text, lang, files)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
    )?;
    let mut fts = tx.prepare_cached("INSERT INTO messages_fts (rowid, text) VALUES (?1, ?2)")?;
    for m in &s.messages {
        msg.execute(params![
            session,
            m.idx,
            m.role.name(),
            m.ts.map(millis),
            m.model,
            m.text,
            m.lang,
            serde_json::to_string(&m.files).expect("paths serialise"),
        ])?;
        fts.execute(params![tx.last_insert_rowid(), cap(&m.text)])?;
    }
    Ok(())
}

fn cap(text: &str) -> &str {
    if text.len() <= FTS_CAP {
        return text;
    }
    let mut end = FTS_CAP;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}
