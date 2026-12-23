//! What the TUI reads from the index besides search results: totals and a session's messages.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use chrono::{TimeZone, Utc};
use rusqlite::{params, Connection};
use serde::Serialize;

use crate::model::{HarnessId, Message, Role, SessionKey};
use crate::Result;

/// Totals over the visible sessions of the index.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct IndexStats {
    pub sessions: usize,
    /// Removed sessions among everything the index holds, hidden subagent ones included.
    pub removed: usize,
    /// Distinct recorded projects.
    pub projects: usize,
    /// Harnesses with at least one session, with their session counts, in table order.
    pub harnesses: Vec<(HarnessId, usize)>,
    /// Distinct (harness, store) pairs holding a session.
    pub stores: usize,
    /// Total size of the indexed store files.
    pub store_bytes: u64,
    /// Size of the index database (and its WAL).
    pub index_bytes: u64,
}

pub(crate) fn stats(conn: &Connection, index_path: &Path) -> Result<IndexStats> {
    let (sessions, projects, stores): (i64, i64, i64) = conn.query_row(
        "SELECT COUNT(*), COUNT(DISTINCT project), COUNT(DISTINCT harness || '/' || store)
         FROM sessions WHERE visible = 1",
        [],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    let mut harnesses = BTreeMap::new();
    let mut stmt =
        conn.prepare("SELECT harness, COUNT(*) FROM sessions WHERE visible = 1 GROUP BY harness")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
    for row in rows {
        let (code, n) = row?;
        if let Some(h) = HarnessId::from_code(&code) {
            harnesses.insert(h, n as usize);
        }
    }
    let store_bytes: i64 = conn.query_row(
        "SELECT COALESCE(SUM(size), 0) FROM store_files WHERE gone = 0",
        [],
        |r| r.get(0),
    )?;
    let index_bytes = ["", "-wal"]
        .iter()
        .filter_map(|suffix| {
            let mut p = index_path.as_os_str().to_owned();
            p.push(suffix);
            std::fs::metadata(PathBuf::from(p)).ok()
        })
        .map(|m| m.len())
        .sum();
    Ok(IndexStats {
        sessions: sessions as usize,
        removed: crate::index::removed_count(conn)?,
        projects: projects as usize,
        harnesses: harnesses.into_iter().collect(),
        stores: stores as usize,
        store_bytes: store_bytes.max(0) as u64,
        index_bytes,
    })
}

/// A session's messages for the reader, with the ones cut at the index's text cap marked.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Transcript {
    pub messages: Vec<Message>,
    /// `idx` of every message whose text was cut at the cap (reveal re-reads the full text).
    pub truncated: BTreeSet<u32>,
}

impl Transcript {
    pub fn is_truncated(&self, idx: u32) -> bool {
        self.truncated.contains(&idx)
    }
}

/// The visible copy's messages, in order (text redacted, as indexed).
pub(crate) fn session_messages(conn: &Connection, key: &SessionKey) -> Result<Vec<Message>> {
    Ok(transcript(conn, key)?.messages)
}

/// The visible copy's messages with their truncation marks.
pub(crate) fn transcript(conn: &Connection, key: &SessionKey) -> Result<Transcript> {
    let mut stmt = conn.prepare_cached(
        "SELECT m.idx, m.role, m.ts, m.model, m.text, m.lang, m.files, m.truncated
         FROM messages m JOIN sessions s ON s.id = m.session
         WHERE s.visible = 1 AND s.harness = ?1 AND s.sid = ?2
         ORDER BY m.idx",
    )?;
    let rows = stmt.query_map(params![key.harness.code(), key.id], |r| {
        let message = Message {
            idx: r.get(0)?,
            role: Role::from_name(&r.get::<_, String>(1)?).unwrap_or(Role::Tool),
            ts: r
                .get::<_, Option<i64>>(2)?
                .and_then(|ms| Utc.timestamp_millis_opt(ms).single()),
            model: r.get(3)?,
            text: r.get(4)?,
            lang: r.get(5)?,
            files: serde_json::from_str(&r.get::<_, String>(6)?).unwrap_or_default(),
        };
        Ok((message, r.get::<_, bool>(7)?))
    })?;
    let mut out = Transcript::default();
    for row in rows {
        let (message, truncated) = row?;
        if truncated {
            out.truncated.insert(message.idx);
        }
        out.messages.push(message);
    }
    Ok(out)
}
