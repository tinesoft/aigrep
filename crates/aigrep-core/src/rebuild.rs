//! What a rebuild would drop (ADR 0007): the format of an index file, how many removed sessions
//! an index of any format holds, and their export as Markdown.
//!
//! An index of another format is read without touching it. Opening it normally, even read-only,
//! creates or checkpoints its `-wal` and `-shm` files.

use std::collections::HashMap;
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use rusqlite::{Connection, ErrorCode, OpenFlags, Row};

use crate::adapters::snapshot::{sidecar, Snapshot};
use crate::export::{self, ExportOptions};
use crate::index::{file_key, removed_count, Key};
use crate::model::{HarnessId, Message, Role, SessionKey, SessionKind};
use crate::query::{time, SessionSummary};
use crate::{Error, Result};

/// What a refused rebuild would have dropped from the index for good.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AtStake {
    /// This many removed sessions (at least one). [`crate::Aigrep::export_removed`] writes them
    /// out first.
    Removed(usize),
    /// The index is damaged, so nobody can tell whether it holds removed sessions; says why.
    Unreadable(String),
}

impl fmt::Display for AtStake {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AtStake::Removed(n) => {
                let s = if *n == 1 { "" } else { "s" };
                write!(
                    f,
                    "the index must be rebuilt, which would drop {n} removed session{s} for good \
                     (their harness no longer keeps them)"
                )
            }
            AtStake::Unreadable(why) => write!(
                f,
                "the index can't be read ({why}), and rebuilding it would drop any removed \
                 session it holds for good"
            ),
        }
    }
}

/// The sessions a refused rebuild would drop and read again, for the user to decide on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemovedSessions {
    /// How many removed sessions each harness has, most first; none without one.
    pub by_harness: Vec<(HarnessId, usize)>,
    /// How many sessions the index holds that weren't removed at the last rescan.
    pub others: usize,
    /// The name an export gives the removed session updated last.
    pub file_name: Option<String>,
}

/// `PRAGMA user_version` of an index file, read from the file's header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Format {
    /// No file.
    Missing,
    /// An empty file: SQLite creates one before the schema is written.
    Empty,
    Version(i32),
    /// Not the header of a SQLite file.
    Unknown,
}

impl Format {
    /// Reads the header itself, not through SQLite. The version is written while the index is
    /// created, before it has a WAL, so the main file always holds it.
    pub(crate) fn of(path: &Path) -> Result<Format> {
        const MAGIC: &[u8] = b"SQLite format 3\0";
        const USER_VERSION: usize = 60;
        let file = match File::open(path) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Format::Missing),
            Err(e) => return Err(e.into()),
        };
        let mut header = vec![];
        file.take(100).read_to_end(&mut header)?;
        Ok(match header.get(USER_VERSION..USER_VERSION + 4) {
            _ if header.is_empty() => Format::Empty,
            Some(v) if header.starts_with(MAGIC) => {
                Format::Version(i32::from_be_bytes(v.try_into().expect("4 bytes")))
            }
            _ => Format::Unknown,
        })
    }
}

/// [`Error::WouldDropRemoved`] when the index at `path`, of another format, holds removed
/// sessions or is too damaged to tell. Leaves the index and its sidecar files as they are.
pub(crate) fn check_other_format(path: &Path) -> Result<()> {
    read_untouched(path, check)
}

/// Runs `read` on the index at `path`, leaving the index and its sidecar files as they are.
fn read_untouched<T>(path: &Path, read: impl Fn(&Connection) -> Result<T>) -> Result<T> {
    // Mostly there is no WAL (the last connection to close deletes it), and the file can be read
    // in place, however large it is.
    if fs::metadata(sidecar(path, "-wal")).map_or(0, |m| m.len()) == 0 {
        let before = keys(path);
        let done = open_immutable(path)
            .map_err(Error::from)
            .and_then(|conn| read(&conn));
        if keys(path) == before {
            return done;
        }
    }
    let snapshot = settled_snapshot(path)?;
    let conn = Connection::open(snapshot.db()).map_err(damage)?;
    read(&conn)
}

/// [`Error::WouldDropRemoved`] when `conn` holds removed sessions, or is too damaged to tell.
pub(crate) fn check(conn: &Connection) -> Result<()> {
    match removed_count(conn).map_err(damaged)? {
        0 => Ok(()),
        n => Err(Error::WouldDropRemoved(AtStake::Removed(n))),
    }
}

/// An error that says the index itself is broken becomes [`AtStake::Unreadable`]. Any other (a
/// lock, a full disk, a permission) stays as it is: it can pass, and is no reason to rebuild.
pub(crate) fn damaged(e: Error) -> Error {
    match e {
        Error::Index(e) => damage(e),
        e => e,
    }
}

fn damage(e: rusqlite::Error) -> Error {
    match e.sqlite_error_code() {
        // `Unknown` is SQLite's generic error: a table or a column that isn't there. No code at
        // all is a value of the wrong type.
        Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase | ErrorCode::Unknown) | None => {
            Error::WouldDropRemoved(AtStake::Unreadable(e.to_string()))
        }
        Some(_) => Error::Index(e),
    }
}

/// Opens the file with no lock and no sidecar file, ignoring any WAL: only for a file nobody
/// writes meanwhile.
fn open_immutable(path: &Path) -> rusqlite::Result<Connection> {
    let mut uri = String::from("file://");
    let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let path = if cfg!(windows) {
        let path = path.to_string_lossy().replace('\\', "/");
        // `C:/…` needs a slash before the drive; `//server/share/…` has its own.
        let slash = if path.starts_with('/') { "" } else { "/" };
        format!("{slash}{path}").into_bytes()
    } else {
        path.into_os_string().into_encoded_bytes()
    };
    for b in path {
        match b {
            b'/' | b':' | b'.' | b'-' | b'_' | b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z' => {
                uri.push(b as char)
            }
            b => uri.push_str(&format!("%{b:02X}")),
        }
    }
    uri.push_str("?immutable=1");
    Connection::open_with_flags(
        uri,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI,
    )
}

/// A copy of the index and its WAL, taken while nobody wrote to them.
fn settled_snapshot(path: &Path) -> Result<Snapshot> {
    let parent = path.with_file_name("snapshots");
    for attempt in 0..5 {
        if attempt > 0 {
            thread::sleep(Duration::from_millis(200));
        }
        let before = keys(path);
        let snapshot = Snapshot::take(path, &parent)?;
        if keys(path) == before {
            return Ok(snapshot);
        }
    }
    Err(Error::Io(io::Error::new(
        io::ErrorKind::WouldBlock,
        "another aigrep is writing to the index: try again once it is done, or close it",
    )))
}

fn keys(path: &Path) -> [Option<Key>; 2] {
    [file_key(path), file_key(&sidecar(path, "-wal"))]
}

/// See [`crate::Aigrep::describe_removed`].
pub(crate) fn describe_removed(path: &Path) -> Result<RemovedSessions> {
    read_untouched(path, |conn| {
        let (counts, others) = counts(conn).map_err(damage)?;
        let mut by_harness: Vec<(HarnessId, usize)> = HarnessId::ALL
            .iter()
            .filter_map(|h| Some((*h, *counts.get(h.code())?)))
            .collect();
        by_harness.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
        // Only an example: what stops it here is reported by the export itself.
        let sessions = removed_sessions(conn).unwrap_or_default();
        let newest = sessions.iter().map(|(_, s)| s).max_by_key(|s| s.updated);
        Ok(RemovedSessions {
            by_harness,
            others,
            file_name: newest.map(export::file_name),
        })
    })
}

/// The removed sessions by harness code, and how many others there are (each copy of a session
/// has a row). Reads only the stable columns.
fn counts(conn: &Connection) -> rusqlite::Result<(HashMap<String, usize>, usize)> {
    let removed = conn
        .prepare("SELECT harness, COUNT(*) FROM sessions WHERE removed = 1 GROUP BY harness")?
        .query_map([], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? as usize)))?
        .collect::<rusqlite::Result<_>>()?;
    let others: i64 = conn.query_row(
        "SELECT COUNT(*) FROM (SELECT DISTINCT harness, sid FROM sessions WHERE removed = 0)",
        [],
        |r| r.get(0),
    )?;
    Ok((removed, others as usize))
}

/// Writes every removed session of the index at `path`, of any format from schema 7 on, to its
/// own new file in `dir`. See [`crate::Aigrep::export_removed`].
pub(crate) fn export_removed(path: &Path, dir: &Path) -> Result<Vec<PathBuf>> {
    let snapshot = settled_snapshot(path)?;
    let conn = Connection::open(snapshot.db()).map_err(damage)?;
    let sessions = removed_sessions(&conn)?;
    let options = ExportOptions {
        front_matter: true,
        ..ExportOptions::default()
    };
    fs::create_dir_all(dir).map_err(|e| cant_write(dir, e))?;
    let mut files = vec![];
    for (id, session) in &sessions {
        let text = export::markdown(session, &messages(&conn, *id)?, &[], &options);
        files.push(write_new(&dir.join(export::file_name(session)), &text)?);
    }
    Ok(files)
}

/// Writes `text` to `path`, or to the first `<stem> (n).md` that is free.
fn write_new(path: &Path, text: &str) -> Result<PathBuf> {
    let stem = path.with_extension("");
    let mut to = path.to_path_buf();
    let mut n = 1;
    let mut file = loop {
        match OpenOptions::new().write(true).create_new(true).open(&to) {
            Ok(file) => break file,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                n += 1;
                let mut name = stem.clone().into_os_string();
                name.push(format!(" ({n}).md"));
                to = PathBuf::from(name);
            }
            Err(e) => return Err(cant_write(&to, e)),
        }
    };
    if let Err(e) = file.write_all(text.as_bytes()) {
        drop(file);
        let _ = fs::remove_file(&to);
        return Err(cant_write(&to, e));
    }
    Ok(to)
}

fn cant_write(path: &Path, source: io::Error) -> Error {
    Error::CantWrite {
        path: path.to_path_buf(),
        source,
    }
}

/// The removed sessions, oldest first, by row id. Reads only the stable columns that
/// `SCHEMA_VERSION` lists; what they don't hold is left empty (the export doesn't show it).
fn removed_sessions(conn: &Connection) -> Result<Vec<(i64, SessionSummary)>> {
    let read = |r: &Row| {
        let code: String = r.get(1)?;
        let Some(harness) = HarnessId::from_code(&code) else {
            return Ok(Err(code));
        };
        let session = SessionSummary {
            key: SessionKey {
                harness,
                id: r.get(2)?,
            },
            synthetic_id: false,
            store: String::new(),
            source_path: PathBuf::new(),
            project: r.get::<_, Option<String>>(3)?.map(PathBuf::from),
            title: None,
            branch: r.get(4)?,
            models: serde_json::from_str(&r.get::<_, String>(5)?).unwrap_or_default(),
            started: time(r.get(6)?),
            updated: time(r.get(7)?),
            kind: SessionKind::Main,
            parent: None,
            resume_off: None,
            removed: true,
        };
        Ok(Ok((r.get(0)?, session)))
    };
    let rows = conn
        .prepare(
            "SELECT id, harness, sid, project, branch, models, started, updated
             FROM sessions WHERE removed = 1 ORDER BY started, id",
        )
        .and_then(|mut stmt| {
            stmt.query_map([], read)?
                .collect::<rusqlite::Result<Vec<_>>>()
        })
        .map_err(damage)?;
    rows.into_iter()
        .map(|row| {
            row.map_err(|code| {
                Error::Io(io::Error::other(format!(
                    "can't export the sessions of `{code}`, a harness this aigrep doesn't know: \
                     export them with the aigrep version that indexed them"
                )))
            })
        })
        .collect()
}

/// The messages of the session at row `session`, from the stable columns.
fn messages(conn: &Connection, session: i64) -> Result<Vec<Message>> {
    let read = |r: &Row| {
        Ok(Message {
            idx: r.get(0)?,
            role: Role::from_name(&r.get::<_, String>(1)?).unwrap_or(Role::Tool),
            ts: r.get::<_, Option<i64>>(2)?.map(time),
            model: None,
            text: r.get(3)?,
            lang: r.get(4)?,
            files: serde_json::from_str(&r.get::<_, String>(5)?).unwrap_or_default(),
        })
    };
    conn.prepare_cached(
        "SELECT idx, role, ts, text, lang, files FROM messages WHERE session = ?1 ORDER BY idx",
    )
    .and_then(|mut stmt| stmt.query_map([session], read)?.collect())
    .map_err(damage)
}
