//! What a rebuild would drop (ADR 0007): the format of an index file, which sessions of an index
//! of any format no rebuild can bring back, and their export as Markdown. Those are the sessions
//! marked removed, the ones no store holds any more though no rescan has seen it yet, and the
//! ones whose store can't be read now: [`Holdings::sort`] decides.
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
use crate::adapters::{beside, discover, read_store, Adapter, Collect, Lost, Missing, StoreFile};
use crate::browse::Transcript;
use crate::config::{Config, Removed};
use crate::export;
use crate::index::{
    file_key, path_text, rescan_key, schema_of, Key, FIRST_SCHEMA_WITH_BESIDE,
    FIRST_SCHEMA_WITH_REMOVED,
};
use crate::model::{HarnessId, Message, Role, SessionKey, SessionKind};
use crate::query::{time, SessionSummary};
use crate::{Env, Error, Result};

/// What a refused rebuild would have dropped from the index for good.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AtStake {
    /// These sessions (at least one). [`crate::Aigrep::export_dropped`] writes them out first.
    /// Boxed to keep every [`Error`] small.
    Sessions(Box<DroppedSessions>),
    /// The index is damaged, so nobody can tell whether it holds removed sessions; says why.
    Unreadable(String),
}

impl AtStake {
    /// Whether the user, having agreed to lose `self`, has agreed to lose `now`: every session
    /// in it was already there.
    pub(crate) fn covers(&self, now: &AtStake) -> bool {
        match (self, now) {
            (AtStake::Sessions(agreed), AtStake::Sessions(now)) => now.keys.is_subset(&agreed.keys),
            (AtStake::Unreadable(_), AtStake::Unreadable(_)) => true,
            _ => false,
        }
    }
}

impl fmt::Display for AtStake {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AtStake::Sessions(sessions) => write!(
                f,
                "the index must be rebuilt, which would drop {} {}{} for good ({})",
                sessions.count(),
                sessions.noun(),
                if sessions.count() == 1 { "" } else { "s" },
                sessions.why()
            ),
            AtStake::Unreadable(why) => write!(
                f,
                "the index can't be read ({why}), and rebuilding it would drop any removed \
                 session it holds for good"
            ),
        }
    }
}

/// The harness code and id of a session, as the index writes them.
type SessionId = (String, String);

/// The sessions a rebuild would drop for good, for the user to decide on: what they agree to lose
/// is these sessions, and no other.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DroppedSessions {
    keys: HashSet<SessionId>,
    /// How many of them each harness has, most first; none without one.
    pub by_harness: Vec<(HarnessId, usize)>,
    /// As `by_harness`, of the `unreadable` ones only.
    pub unreadable_by_harness: Vec<(HarnessId, usize)>,
    /// How many of them aren't known to be removed: their store can't be read now, or no longer
    /// gives all their messages, though no rescan would notice.
    pub unreadable: usize,
    /// How many sessions the index holds that a rebuild reads again.
    pub others: usize,
    /// The name an export gives the one updated last, when a rebuild was refused over them.
    pub file_name: Option<String>,
}

impl DroppedSessions {
    /// `removed` and `unreadable` have no session in common. Its `file_name` left out.
    fn new(removed: Vec<SessionId>, unreadable: Vec<SessionId>, others: usize) -> Self {
        let unreadable_by_harness = by_harness(&unreadable);
        let count = unreadable.len();
        let mut all = removed;
        all.extend(unreadable);
        DroppedSessions {
            by_harness: by_harness(&all),
            unreadable_by_harness,
            keys: all.into_iter().collect(),
            unreadable: count,
            others,
            file_name: None,
        }
    }

    pub fn count(&self) -> usize {
        self.keys.len()
    }

    /// What they are, for one: `removed session`, or `session` when some aren't known to be
    /// removed.
    pub fn noun(&self) -> &'static str {
        if self.unreadable == 0 {
            "removed session"
        } else {
            "session"
        }
    }

    /// Why a rebuild can't bring them back.
    pub fn why(&self) -> String {
        let n = self.count();
        match (self.unreadable, n) {
            (0, 1) => "its harness no longer keeps it".into(),
            (0, _) => "their harness no longer keeps them".into(),
            (1, 1) => "its store can't be read now".into(),
            (unreadable, _) if unreadable == n => "their stores can't be read now".into(),
            (unreadable, _) => format!(
                "{} removed, {unreadable} in a store that can't be read now",
                n - unreadable
            ),
        }
    }
}

/// How many of `sessions` each harness has, most first; none without one.
fn by_harness(sessions: &[SessionId]) -> Vec<(HarnessId, usize)> {
    let of = |h: &HarnessId| sessions.iter().filter(|(code, _)| code == h.code()).count();
    let mut counts: Vec<(HarnessId, usize)> = HarnessId::ALL
        .iter()
        .map(|h| (*h, of(h)))
        .filter(|(_, n)| *n > 0)
        .collect();
    counts.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    counts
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

/// [`Error::WouldDropRemoved`] when a rebuild of the index at `path`, of another format, would
/// drop sessions for good, or it is too damaged to tell. Leaves the index and its sidecar files as
/// they are.
pub(crate) fn check_other_format(path: &Path, env: &Env, adapters: &[&dyn Adapter]) -> Result<()> {
    let holdings = read_untouched(path, Holdings::read)?;
    refuse(holdings.at_stake(env, adapters), |keys| {
        read_untouched(path, |conn| newest_file_name(conn, keys))
    })
}

/// [`Error::WouldDropRemoved`] over `dropped`, once it has its `file_name`; `Ok` when it is empty.
fn refuse(
    mut dropped: DroppedSessions,
    file_name: impl FnOnce(&HashSet<SessionId>) -> Result<Option<String>>,
) -> Result<()> {
    if dropped.count() == 0 {
        return Ok(());
    }
    dropped.file_name = file_name(&dropped.keys)?;
    Err(Error::WouldDropRemoved(AtStake::Sessions(Box::new(
        dropped,
    ))))
}

/// The name an export gives the session of `keys` updated last.
fn newest_file_name(conn: &Connection, keys: &HashSet<SessionId>) -> Result<Option<String>> {
    // Only an example: what stops it here is reported by the export itself.
    let sessions = sessions_named(conn, keys).unwrap_or_default();
    let newest = sessions.iter().map(|(_, s)| s).max_by_key(|s| s.updated);
    Ok(newest.map(export::file_name))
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

/// [`Error::WouldDropRemoved`] when a rebuild of `conn` would drop sessions for good, or it is too
/// damaged to tell.
pub(crate) fn check(conn: &Connection, env: &Env, adapters: &[&dyn Adapter]) -> Result<()> {
    let dropped = Holdings::read(conn)?.at_stake(env, adapters);
    refuse(dropped, |keys| newest_file_name(conn, keys))
}

/// See [`crate::Aigrep::removable`].
pub(crate) fn removable(
    conn: &Connection,
    env: &Env,
    adapters: &[&dyn Adapter],
) -> Result<DroppedSessions> {
    let holdings = Holdings::read(conn)?;
    let sorted = holdings.sort(env, adapters);
    let mut removed = sorted.marked;
    removed.extend(sorted.vanished);
    let others = holdings.sessions.len() - removed.len();
    Ok(DroppedSessions::new(removed, vec![], others))
}

/// What an index of any format holds: its sessions, and the store files they were read from.
#[derive(Default)]
struct Holdings {
    sessions: HashMap<SessionId, Copies>,
    /// The store files it read, by harness code and path.
    files: HashMap<(String, String), KnownFile>,
}

/// A store file as it was when the index last read it.
struct KnownFile {
    key: Key,
    /// How many files beside it were there; `None` in an index too old to say.
    beside: Option<usize>,
}

/// Every copy of one session.
#[derive(Default)]
struct Copies {
    list: Vec<SessionCopy>,
    /// One isn't marked removed, so the session isn't.
    kept: bool,
}

/// One copy of a session.
struct SessionCopy {
    /// Its store file.
    path: StorePath,
    /// How many messages the index holds of it.
    messages: usize,
}

/// The path of a store file, as the index writes it.
type StorePath = String;

/// The sessions of an index that a rebuild can't be sure to read again.
#[derive(Default)]
struct Sorted {
    /// Marked removed.
    marked: Vec<SessionId>,
    /// No store holds them any more, though they aren't marked yet.
    vanished: Vec<SessionId>,
    /// They may still be in a store, which can't be read now.
    unreadable: Vec<SessionId>,
}

impl Holdings {
    /// Reads only the stable columns that `SCHEMA_VERSION` lists.
    fn read(conn: &Connection) -> Result<Holdings> {
        let version = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .map_err(damage)?;
        let schema = schema_of(version);
        let marks_removed = schema >= FIRST_SCHEMA_WITH_REMOVED;
        match Self::read_rows(conn, schema) {
            // A schema older than the first release, without the columns this needs.
            Err(e) if !marks_removed && lacks_columns(&e) => Ok(Holdings::default()),
            read => read.map_err(damage),
        }
    }

    fn read_rows(conn: &Connection, schema: i32) -> rusqlite::Result<Holdings> {
        let mut out = Holdings::default();
        let since = |first, column, before| if schema >= first { column } else { before };
        let removed = since(FIRST_SCHEMA_WITH_REMOVED, "removed", "0");
        let mut stmt = conn.prepare(&format!(
            "SELECT harness, sid, source_path, {removed},
                (SELECT COUNT(*) FROM messages m WHERE m.session = sessions.id)
             FROM sessions"
        ))?;
        let mut rows = stmt.query([])?;
        while let Some(r) = rows.next()? {
            let copies = out.sessions.entry((r.get(0)?, r.get(1)?)).or_default();
            copies.list.push(SessionCopy {
                path: r.get(2)?,
                messages: r.get::<_, i64>(4)? as usize,
            });
            copies.kept |= !r.get::<_, bool>(3)?;
        }
        let beside = since(FIRST_SCHEMA_WITH_BESIDE, "beside", "NULL");
        let mut stmt = conn.prepare(&format!(
            "SELECT harness, path, mtime, size, {beside} FROM store_files"
        ))?;
        let mut rows = stmt.query([])?;
        while let Some(r) = rows.next()? {
            let file = KnownFile {
                key: (r.get(2)?, r.get(3)?),
                beside: r.get::<_, Option<i64>>(4)?.map(|n| n as usize),
            };
            out.files.insert((r.get(0)?, r.get(1)?), file);
        }
        Ok(out)
    }

    /// What a rebuild would drop, its `file_name` left out.
    fn at_stake(&self, env: &Env, adapters: &[&dyn Adapter]) -> DroppedSessions {
        let Sorted {
            marked: mut removed,
            vanished,
            unreadable,
        } = self.sort(env, adapters);
        // Under `delete` the next rescan drops vanished sessions without asking, so a rebuild
        // may too. It never drops the ones in a store it can't read.
        let asked = Config::read(env).index.removed == Removed::Keep;
        let others = self.sessions.len() - removed.len() - vanished.len() - unreadable.len();
        if asked {
            removed.extend(vanished);
        }
        DroppedSessions::new(removed, unreadable, others)
    }

    /// Finds the sessions no store is known to hold. It reads only store files that are new or
    /// changed since the index read them, held a removed session, or lack a file beside them: one
    /// adapter per thread, as a rescan does.
    fn sort(&self, env: &Env, adapters: &[&dyn Adapter]) -> Sorted {
        let mut sorted = Sorted::default();
        let mut by_harness: HashMap<&str, Unresolved> = HashMap::new();
        for (key, copies) in &self.sessions {
            by_harness
                .entry(&key.0)
                .or_default()
                .insert(&key.1, Waiting::new(copies));
        }
        let outcomes: Vec<(&str, Unresolved)> = thread::scope(|scope| {
            let threads: Vec<_> = by_harness
                .into_iter()
                .map(|(code, sessions)| {
                    let adapter = adapters.iter().find(|a| a.info().id.code() == code);
                    scope.spawn(move || match adapter {
                        Some(adapter) => (code, self.not_found(*adapter, env, sessions)),
                        None => (code, without_adapter(sessions)),
                    })
                })
                .collect();
            let join = |t: thread::ScopedJoinHandle<'_, _>| {
                t.join().unwrap_or_else(|e| std::panic::resume_unwind(e))
            };
            threads.into_iter().map(join).collect()
        });
        for (code, sessions) in outcomes {
            for (sid, waiting) in sessions {
                let key = (code.to_string(), sid.to_string());
                if !waiting.copies.kept {
                    sorted.marked.push(key);
                } else if waiting.unreadable {
                    sorted.unreadable.push(key);
                } else {
                    sorted.vanished.push(key);
                }
            }
        }
        sorted
    }

    /// Those of `sessions` that no store file of `adapter`'s harness gives.
    fn not_found<'a>(
        &self,
        adapter: &dyn Adapter,
        env: &Env,
        mut sessions: Unresolved<'a>,
    ) -> Unresolved<'a> {
        let code = adapter.info().id.code();
        let found = discover(adapter, env);
        // The index holds paths as lossy text: one that isn't UTF-8 only seems gone.
        let files: HashMap<String, &StoreFile> = found
            .files
            .iter()
            .map(|f| (path_text(&f.path), f))
            .collect();
        let known = |path: &str| self.files.get(&(code.into(), path.into()));
        let unchanged = |path: &str, file: &StoreFile| {
            known(path).is_some_and(|known| rescan_key(file) == Some(known.key))
        };
        let is_db = |copy: &SessionCopy| files.get(&copy.path).is_some_and(|f| f.sqlite);

        // What each store file the index read says about its sessions.
        let mut says: HashMap<&str, Says> = HashMap::new();
        sessions.retain(|_, waiting| {
            if !waiting.copies.kept {
                // Its store file may be back, or hold it again.
                let paths = waiting.copies.list.iter().map(|copy| copy.path.clone());
                waiting.on.extend(paths);
                return true;
            }
            // A database first: once it holds the session, its other files needn't be looked at.
            let mut copies: Vec<&SessionCopy> = waiting.copies.list.iter().collect();
            copies.sort_by_key(|copy| !is_db(copy));
            for copy in copies {
                let path = &copy.path;
                let says = says.entry(path).or_insert_with(|| match files.get(path) {
                    Some(file) if unchanged(path, file) => match File::open(&file.path) {
                        Err(_) => Says::Unreadable,
                        Ok(_) => {
                            let known = known(path).and_then(|known| known.beside);
                            match beside::may_give_less(adapter, file, known) {
                                true => Says::Compare,
                                false => Says::Holds,
                            }
                        }
                    },
                    Some(_) => Says::Read(path.clone()),
                    None => match found.missing(Path::new(path)) {
                        Missing::Gone => Says::Gone,
                        // The user's choice, not a loss.
                        Missing::LeftOut => Says::Holds,
                        Missing::Replaced(by) => Says::Read(path_text(&by)),
                        Missing::Unknown => Says::Unreadable,
                    },
                });
                match says {
                    Says::Holds => return false,
                    Says::Gone => {}
                    Says::Unreadable => waiting.unreadable = true,
                    Says::Read(path) => waiting.on.push(path.clone()),
                    Says::Compare => {
                        waiting.on.push(path.clone());
                        waiting.unreadable = true;
                        waiting.whole = Some(copy);
                    }
                }
            }
            true
        });

        // First the files they were in, then the ones they may have moved to.
        let first: HashSet<String> = sessions
            .values()
            .flat_map(|waiting| waiting.on.iter().cloned())
            .collect();
        let (first, rest): (Vec<_>, Vec<_>) = files
            .into_iter()
            .partition(|(path, _)| first.contains(path));
        let rest = rest.into_iter().filter(|(path, f)| !unchanged(path, f));
        for (path, file) in first.into_iter().chain(rest) {
            if sessions.is_empty() {
                break;
            }
            let mut sink = Collect::default();
            read_store(adapter, file, env, &mut sink);
            for session in &sink.sessions {
                let id = session.key.id.as_str();
                let gives_less = |waiting: &Waiting| {
                    let whole = waiting.whole.filter(|copy| copy.path == path);
                    whole.is_some_and(|copy| session.messages.len() < copy.messages)
                };
                if !sessions.get(id).is_some_and(gives_less) {
                    sessions.remove(id);
                }
            }
            for (id, waiting) in &mut sessions {
                let may_hold = match &sink.lost {
                    // It says nothing about sessions the index read elsewhere.
                    Lost::Unknown => waiting.on.contains(&path),
                    lost => lost.may_hold(id),
                };
                waiting.unreadable |= may_hold;
            }
        }
        sessions
    }
}

/// Sessions not found in a store yet, by id.
type Unresolved<'a> = HashMap<&'a str, Waiting<'a>>;

struct Waiting<'a> {
    copies: &'a Copies,
    /// The store files to read that may still hold it.
    on: Vec<StorePath>,
    /// A store that may hold it can't be read, or no longer gives all its messages.
    unreadable: bool,
    /// The copy whose store file is unchanged, but lacks a file beside it: it is still held when
    /// the store file gives as many messages.
    whole: Option<&'a SessionCopy>,
}

impl<'a> Waiting<'a> {
    fn new(copies: &'a Copies) -> Self {
        Waiting {
            copies,
            on: vec![],
            unreadable: false,
            whole: None,
        }
    }
}

/// What a store file says about the sessions the index read from it.
enum Says {
    /// A rebuild reads them again, or leaves them out as the user's settings ask.
    Holds,
    Gone,
    Unreadable,
    /// This store file must be read to know.
    Read(StorePath),
    /// It is unchanged, but must be read to know whether the files beside it still give as much.
    Compare,
}

/// Those of `sessions`, of a harness this aigrep doesn't know, whose store files are gone.
fn without_adapter(mut sessions: Unresolved) -> Unresolved {
    sessions.retain(|_, waiting| {
        if !waiting.copies.kept {
            return true;
        }
        for copy in &waiting.copies.list {
            match Path::new(&copy.path).try_exists() {
                Ok(true) => return false,
                Ok(false) => {}
                Err(_) => waiting.unreadable = true,
            }
        }
        true
    });
    sessions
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

/// Writes each session of `dropped` in the index at `path`, of any format, to its own new file in
/// `dir`. See [`crate::Aigrep::export_dropped`].
pub(crate) fn export(
    path: &Path,
    dropped: &DroppedSessions,
    dir: &Path,
    on_progress: &mut dyn FnMut(usize),
) -> Result<Vec<PathBuf>> {
    let snapshot = settled_snapshot(path)?;
    let conn = Connection::open(snapshot.db()).map_err(damage)?;
    let sessions = sessions_named(&conn, &dropped.keys)?;
    fs::create_dir_all(dir).map_err(|e| cant_write(dir, e))?;
    let mut files = vec![];
    for (id, session) in &sessions {
        // This is the only copy left.
        let text = export::everything(session, &transcript(&conn, *id)?);
        files.push(write_new(&dir.join(export::file_name(session)), &text)?);
        on_progress(files.len());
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

/// The sessions `keys` names, oldest first, each with the row of the copy aigrep shows. Reads only
/// the stable columns that `SCHEMA_VERSION` lists; what they don't hold is left empty (the export
/// doesn't show it).
fn sessions_named(
    conn: &Connection,
    keys: &HashSet<SessionId>,
) -> Result<Vec<(i64, SessionSummary)>> {
    if keys.is_empty() {
        return Ok(vec![]);
    }
    let mut seen = HashSet::new();
    let read = |r: &Row| {
        let key: SessionId = (r.get(1)?, r.get(2)?);
        if !keys.contains(&key) || !seen.insert(key.clone()) {
            return Ok(None);
        }
        let (code, id) = key;
        let Some(harness) = HarnessId::from_code(&code) else {
            return Ok(Some(Err(code)));
        };
        let session = SessionSummary {
            key: SessionKey { harness, id },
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
             FROM sessions ORDER BY visible DESC, started, id",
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
fn transcript(conn: &Connection, session: i64) -> Result<Transcript> {
    let read = |r: &Row| {
        let message = Message {
            idx: r.get(0)?,
            role: Role::from_name(&r.get::<_, String>(1)?).unwrap_or(Role::Tool),
            ts: r.get::<_, Option<i64>>(2)?.map(time),
            model: None,
            text: r.get(3)?,
            lang: r.get(4)?,
            files: serde_json::from_str(&r.get::<_, String>(5)?).unwrap_or_default(),
        };
        Ok((message, r.get::<_, bool>(6)?))
    };
    let rows = conn
        .prepare_cached(
            "SELECT idx, role, ts, text, lang, files, truncated
             FROM messages WHERE session = ?1 ORDER BY idx",
        )
        .and_then(|mut stmt| {
            stmt.query_map([session], read)?
                .collect::<rusqlite::Result<Vec<_>>>()
        })
        .map_err(damage)?;
    let mut out = Transcript::default();
    for (message, truncated) in rows {
        if truncated {
            out.truncated.insert(message.idx);
        }
        out.messages.push(message);
    }
    Ok(out)
}
