//! What a rebuild would drop (ADR 0007): the format of an index file, how many removed sessions
//! an index of any format holds, and their export as Markdown. Those are the sessions marked
//! removed, and the ones whose store files vanished since the last rescan: [`Holdings::sort`]
//! decides, for the count, the launch modal and the export alike.
//!
//! An index of another format is read without touching it. Opening it normally, even read-only,
//! creates or checkpoints its `-wal` and `-shm` files.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use rusqlite::{Connection, ErrorCode, OpenFlags, Row};

use crate::adapters::snapshot::{sidecar, Snapshot};
use crate::adapters::{discover, read_store, Adapter, Collect};
use crate::config::{Config, Removed};
use crate::export::{self, ExportOptions};
use crate::index::{file_key, path_text, rescan_key, schema_of, Key, FIRST_SCHEMA_WITH_REMOVED};
use crate::model::{HarnessId, Message, Role, SessionKey, SessionKind};
use crate::query::{time, SessionSummary};
use crate::{Env, Error, Result};

/// What a refused rebuild would have dropped from the index for good.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AtStake {
    /// This many removed sessions (at least one), whether or not a rescan has marked them yet.
    /// [`crate::Aigrep::export_removed`] writes them out first.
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
    /// How many sessions the index holds that aren't removed ones.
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
pub(crate) fn check_other_format(path: &Path, env: &Env, adapters: &[&dyn Adapter]) -> Result<()> {
    read_untouched(path, Holdings::read)?.check(env, adapters)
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
pub(crate) fn check(conn: &Connection, env: &Env, adapters: &[&dyn Adapter]) -> Result<()> {
    Holdings::read(conn)?.check(env, adapters)
}

/// What an index of any format holds: its sessions, and the store files they were read from.
#[derive(Default)]
struct Holdings {
    /// The rows of the sessions marked removed.
    marked: HashSet<i64>,
    /// The others, by harness code and session id.
    others: HashMap<(String, String), Copies>,
    /// The rescan key each store file had when it was last read, by harness code and path.
    files: HashMap<(String, String), Key>,
}

/// Every copy of one session.
#[derive(Default)]
struct Copies {
    /// The row of the copy aigrep shows.
    shown: i64,
    /// The store file of each copy.
    paths: Vec<String>,
}

/// The sessions of an index, as a rebuild would treat them.
struct Sorted {
    /// The rows of the removed sessions it would drop, which the user is asked about.
    at_stake: HashSet<i64>,
    /// How many sessions the stores still hold.
    others: usize,
}

impl Holdings {
    /// Reads only the stable columns that `SCHEMA_VERSION` lists.
    fn read(conn: &Connection) -> Result<Holdings> {
        let version = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .map_err(damage)?;
        let marks_removed = schema_of(version) >= FIRST_SCHEMA_WITH_REMOVED;
        match Self::read_rows(conn, marks_removed) {
            // A schema older than the first release, without the columns this needs.
            Err(e) if !marks_removed && lacks_columns(&e) => Ok(Holdings::default()),
            read => read.map_err(damage),
        }
    }

    fn read_rows(conn: &Connection, marks_removed: bool) -> rusqlite::Result<Holdings> {
        let mut out = Holdings::default();
        let removed = if marks_removed { "removed" } else { "0" };
        let mut stmt = conn.prepare(&format!(
            "SELECT id, harness, sid, visible, source_path, {removed} FROM sessions"
        ))?;
        let mut rows = stmt.query([])?;
        while let Some(r) = rows.next()? {
            let id = r.get(0)?;
            if r.get(5)? {
                out.marked.insert(id);
                continue;
            }
            let copies = out.others.entry((r.get(1)?, r.get(2)?)).or_default();
            if copies.paths.is_empty() || r.get(3)? {
                copies.shown = id;
            }
            copies.paths.push(r.get(4)?);
        }
        let mut stmt = conn.prepare("SELECT harness, path, mtime, size FROM store_files")?;
        let mut rows = stmt.query([])?;
        while let Some(r) = rows.next()? {
            out.files
                .insert((r.get(0)?, r.get(1)?), (r.get(2)?, r.get(3)?));
        }
        Ok(out)
    }

    fn check(&self, env: &Env, adapters: &[&dyn Adapter]) -> Result<()> {
        match self.sort(env, adapters).at_stake.len() {
            0 => Ok(()),
            n => Err(Error::WouldDropRemoved(AtStake::Removed(n))),
        }
    }

    fn sort(&self, env: &Env, adapters: &[&dyn Adapter]) -> Sorted {
        let vanished = self.vanished(env, adapters);
        let others = self.others.len() - vanished.len();
        let mut at_stake = self.marked.clone();
        // Under `delete` the next rescan drops vanished sessions without asking, so a rebuild
        // may too.
        if Config::read(env).index.removed == Removed::Keep {
            at_stake.extend(vanished);
        }
        Sorted { at_stake, others }
    }

    /// The shown rows of the sessions whose every store file is gone, unless a store holds them
    /// in another file by now (moved, archived, migrated). A store file that still exists keeps
    /// its sessions out of this, whether or not an adapter finds it: a setting may exclude it.
    fn vanished(&self, env: &Env, adapters: &[&dyn Adapter]) -> Vec<i64> {
        let mut lost: HashMap<&str, HashMap<&str, &Copies>> = HashMap::new();
        for ((harness, sid), copies) in &self.others {
            // An error (a folder that can't be entered) says nothing: a rescan leaves those alone.
            let gone = |p: &String| matches!(Path::new(p).try_exists(), Ok(false));
            if copies.paths.iter().all(gone) {
                lost.entry(harness).or_default().insert(sid, copies);
            }
        }
        for adapter in adapters {
            let code = adapter.info().id.code();
            let Some(lost) = lost.get_mut(code) else {
                continue;
            };
            let files = discover(*adapter, env).files;
            // The index holds paths as lossy text: one that isn't UTF-8 only seems gone.
            let found: HashSet<String> = files.iter().map(|f| path_text(&f.path)).collect();
            lost.retain(|_, copies| !copies.paths.iter().any(|p| found.contains(p)));
            for file in &files {
                if lost.is_empty() {
                    break;
                }
                // Unchanged since the index read it, so it holds none of them.
                let known = self.files.get(&(code.into(), path_text(&file.path)));
                if known.is_some() && known == rescan_key(file).as_ref() {
                    continue;
                }
                let mut sink = Collect::default();
                read_store(*adapter, file, env, &mut sink);
                for session in &sink.sessions {
                    lost.remove(session.key.id.as_str());
                }
            }
        }
        lost.values()
            .flat_map(|sessions| sessions.values().map(|copies| copies.shown))
            .collect()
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

/// Whether a query named a table or a column that isn't there.
fn lacks_columns(e: &rusqlite::Error) -> bool {
    use rusqlite::Error::{SqlInputError, SqliteFailure};
    matches!(e, SqlInputError { error, .. } | SqliteFailure(error, _)
        if error.code == ErrorCode::Unknown)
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
pub(crate) fn describe_removed(
    path: &Path,
    env: &Env,
    adapters: &[&dyn Adapter],
) -> Result<RemovedSessions> {
    let Sorted { at_stake, others } = read_untouched(path, Holdings::read)?.sort(env, adapters);
    let (counts, sessions) = read_untouched(path, |conn| {
        let counts = by_harness_code(conn, &at_stake).map_err(damage)?;
        // Only an example: what stops it here is reported by the export itself.
        Ok((
            counts,
            removed_sessions(conn, &at_stake).unwrap_or_default(),
        ))
    })?;
    let mut by_harness: Vec<(HarnessId, usize)> = HarnessId::ALL
        .iter()
        .filter_map(|h| Some((*h, *counts.get(h.code())?)))
        .collect();
    by_harness.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    let newest = sessions.iter().map(|(_, s)| s).max_by_key(|s| s.updated);
    Ok(RemovedSessions {
        by_harness,
        others,
        file_name: newest.map(export::file_name),
    })
}

/// How many of the sessions at `rows` each harness code has.
fn by_harness_code(
    conn: &Connection,
    rows: &HashSet<i64>,
) -> rusqlite::Result<HashMap<String, usize>> {
    let mut counts = HashMap::new();
    let mut stmt = conn.prepare("SELECT id, harness FROM sessions")?;
    let mut all = stmt.query([])?;
    while let Some(r) = all.next()? {
        if rows.contains(&r.get(0)?) {
            *counts.entry(r.get(1)?).or_default() += 1;
        }
    }
    Ok(counts)
}

/// Writes every removed session of the index at `path`, of any format, to its own new file in
/// `dir`: the very sessions [`AtStake::Removed`] counts. See [`crate::Aigrep::export_removed`].
pub(crate) fn export_removed(
    path: &Path,
    dir: &Path,
    env: &Env,
    adapters: &[&dyn Adapter],
) -> Result<Vec<PathBuf>> {
    let snapshot = settled_snapshot(path)?;
    let conn = Connection::open(snapshot.db()).map_err(damage)?;
    let at_stake = Holdings::read(&conn)?.sort(env, adapters).at_stake;
    let sessions = removed_sessions(&conn, &at_stake)?;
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

/// The removed sessions at `rows`, oldest first, each with its row. Reads only the stable columns
/// that `SCHEMA_VERSION` lists; what they don't hold is left empty (the export doesn't show it).
fn removed_sessions(conn: &Connection, rows: &HashSet<i64>) -> Result<Vec<(i64, SessionSummary)>> {
    if rows.is_empty() {
        return Ok(vec![]);
    }
    let read = |r: &Row| {
        if !rows.contains(&r.get(0)?) {
            return Ok(None);
        }
        let code: String = r.get(1)?;
        let Some(harness) = HarnessId::from_code(&code) else {
            return Ok(Some(Err(code)));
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
        Ok(Some(Ok((r.get(0)?, session))))
    };
    let sessions = conn
        .prepare(
            "SELECT id, harness, sid, project, branch, models, started, updated
             FROM sessions ORDER BY started, id",
        )
        .and_then(|mut stmt| {
            stmt.query_map([], read)?
                .filter_map(rusqlite::Result::transpose)
                .collect::<rusqlite::Result<Vec<_>>>()
        })
        .map_err(damage)?;
    sessions
        .into_iter()
        .map(|session| {
            session.map_err(|code| {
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
