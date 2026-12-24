//! Helpers shared by the adapters: files a session needs next to its own, JSON access, parse-error counting and
//! splitting agent prose on fenced code blocks.

use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use chrono::{DateTime, Utc};
use serde_json::Value;

use super::listing::entries;
use super::{AdapterWarning, Lost, Sink, StoreFile};
use crate::model::Role;
use crate::Env;

/// `Session::resume_off` for subagent sessions.
pub(super) const SUBAGENT_RESUME_OFF: &str = "subagent · resume the parent session";

/// Reads a file next to the store file that the session needs: `None` when there is none. One
/// that can't be read is reported, and the session must be left out (`Err`), since what it would
/// lack is not known.
pub(super) fn read_beside(path: &Path, out: &mut dyn Sink) -> Result<Option<String>, Unread> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(unread(path, &e, out)),
    }
}

/// [`read_beside`] for a JSON file. One that isn't JSON is counted in `errors` and gives `None`.
pub(super) fn json_beside(
    path: &Path,
    errors: &mut ParseErrors,
    out: &mut dyn Sink,
) -> Result<Option<Value>, Unread> {
    let Some(text) = read_beside(path, out)? else {
        return Ok(None);
    };
    match serde_json::from_str(&text) {
        Ok(v) => Ok(Some(v)),
        Err(e) => {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            errors.add(|| format!("{name}: {e}"));
            Ok(None)
        }
    }
}

/// The paths in a folder the session needs, sorted: none when it doesn't exist. See
/// [`read_beside`].
pub(super) fn entries_beside(dir: &Path, out: &mut dyn Sink) -> Result<Vec<PathBuf>, Unread> {
    match entries(dir) {
        (entries, None) => Ok(entries),
        (_, Some(e)) => Err(unread(dir, &e, out)),
    }
}

/// Something a session needs couldn't be read, which has been reported.
#[derive(Debug)]
pub(super) struct Unread;

fn unread(path: &Path, e: &io::Error, out: &mut dyn Sink) -> Unread {
    out.warning(
        AdapterWarning::StoreUnreadable {
            path: path.to_path_buf(),
            why: e.to_string(),
        },
        Lost::Unknown,
    );
    Unread
}

pub(super) fn str_at<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str)
}

#[derive(Default)]
pub(super) struct ParseErrors {
    pub(super) count: u32,
    pub(super) first: String,
}

impl ParseErrors {
    /// Counts one error, keeping the first one's description.
    pub(super) fn add(&mut self, what: impl FnOnce() -> String) {
        if self.count == 0 {
            self.first = what();
        }
        self.count += 1;
    }

    /// Reports the errors, if any, as one warning, which `lost` these sessions.
    pub(super) fn report(self, lost: Lost, out: &mut dyn Sink) {
        if self.count > 0 {
            out.warning(
                AdapterWarning::ParseErrors {
                    count: self.count,
                    first: self.first,
                },
                lost,
            );
        }
    }
}

pub(super) fn between<'a>(s: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let start = s.find(open)? + open.len();
    let end = s[start..].find(close)? + start;
    Some(&s[start..end])
}

pub(super) fn append(text: &mut String, more: &str) {
    if more.trim().is_empty() {
        return;
    }
    if !text.is_empty() {
        text.push('\n');
    }
    text.push_str(more);
}

/// Splits agent prose on fenced code blocks, in order: prose is `Agent`, fences are `Code`.
pub(super) fn split_fences(text: &str) -> Vec<(Role, Option<String>, String)> {
    let mut out = vec![];
    let mut buf: Vec<&str> = vec![];
    let mut fence: Option<Option<String>> = None;
    let flush = |out: &mut Vec<_>, buf: &mut Vec<&str>, role, lang| {
        let joined = buf.join("\n");
        let body = if role == Role::Code {
            joined.trim_matches('\n')
        } else {
            joined.trim()
        };
        if !body.trim().is_empty() {
            out.push((role, lang, body.to_owned()));
        }
        buf.clear();
    };
    for line in text.lines() {
        if let Some(rest) = line.trim_start().strip_prefix("```") {
            match fence.take() {
                Some(lang) => flush(&mut out, &mut buf, Role::Code, lang),
                None => {
                    flush(&mut out, &mut buf, Role::Agent, None);
                    let lang = rest.trim();
                    fence = Some((!lang.is_empty()).then(|| lang.to_owned()));
                }
            }
        } else {
            buf.push(line);
        }
    }
    match fence {
        Some(lang) => flush(&mut out, &mut buf, Role::Code, lang),
        None => flush(&mut out, &mut buf, Role::Agent, None),
    }
    out
}

/// Distinct values, most frequent first, ties in order of first appearance.
pub(super) fn by_use(uses: &[String]) -> Vec<String> {
    let mut counts: Vec<(&String, usize)> = vec![];
    for m in uses {
        match counts.iter_mut().find(|(n, _)| *n == m) {
            Some((_, c)) => *c += 1,
            None => counts.push((m, 1)),
        }
    }
    counts.sort_by_key(|c| std::cmp::Reverse(c.1));
    counts.into_iter().map(|(m, _)| m.clone()).collect()
}

/// The modification time of a file, for sessions whose store records no time.
pub(super) fn mtime(path: &Path) -> DateTime<Utc> {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .map(DateTime::<Utc>::from)
        .unwrap_or_default()
}

/// An RFC 3339 timestamp.
pub(super) fn parse_ts(text: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(text)
        .ok()
        .map(|t| t.with_timezone(&Utc))
}

/// Calls `record` for every JSON object of a JSONL text, in order. Lines holding several records
/// glued together (`}{`) yield each of them. A trailing line without its newline that fails to
/// parse is a live write in progress and is ignored; other bad lines are counted in `errors`.
pub(super) fn read_jsonl(text: &str, errors: &mut ParseErrors, mut record: impl FnMut(&Value)) {
    let complete = text.ends_with('\n');
    let lines: Vec<&str> = text.lines().collect();
    for (n, line) in lines.iter().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let mut stream = serde_json::Deserializer::from_str(line).into_iter::<Value>();
        let mut bad = None;
        for value in &mut stream {
            match value {
                Ok(v) if v.is_object() => record(&v),
                Ok(_) => bad = Some("not a record".to_owned()),
                Err(e) => {
                    bad = Some(e.to_string());
                    break;
                }
            }
        }
        match bad {
            Some(_) if !complete && n + 1 == lines.len() => {}
            Some(why) => errors.add(|| format!("line {}: {why}", n + 1)),
            None => {}
        }
    }
}

/// Opens a SQLite store from the core's snapshot copy (read-write, so SQLite can replay its WAL:
/// the copy is aigrep's own), or the live file read-only when there is no snapshot.
/// Reports `StoreUnreadable` and returns `None` when it can't be opened.
pub(super) fn open_db(file: &StoreFile, out: &mut dyn Sink) -> Option<rusqlite::Connection> {
    use rusqlite::{Connection, OpenFlags};
    let opened = match &file.snapshot {
        Some(copy) => Connection::open_with_flags(copy, OpenFlags::SQLITE_OPEN_READ_WRITE),
        None => Connection::open_with_flags(&file.path, OpenFlags::SQLITE_OPEN_READ_ONLY),
    };
    // Reading the schema proves the file is a database at all.
    let checked = opened.and_then(|c| {
        c.query_row("SELECT count(*) FROM sqlite_master", [], |_| Ok(()))?;
        Ok(c)
    });
    match checked {
        Ok(conn) => Some(conn),
        Err(e) => {
            out.warning(
                AdapterWarning::StoreUnreadable {
                    path: file.path.clone(),
                    why: e.to_string(),
                },
                Lost::Unknown,
            );
            None
        }
    }
}

/// `name` followed by the tool's string arguments.
pub(super) fn tool_text(name: &str, args: &Value) -> String {
    let values: Vec<&str> = match args {
        Value::Object(map) => map.values().filter_map(Value::as_str).collect(),
        _ => vec![],
    };
    format!("{name} {}", values.join(" ")).trim_end().to_owned()
}

/// The column names of a table (empty when the table doesn't exist).
pub(super) fn columns(conn: &rusqlite::Connection, table: &str) -> Vec<String> {
    conn.prepare(&format!("SELECT name FROM pragma_table_info('{table}')"))
        .and_then(|mut s| s.query_map([], |r| r.get(0))?.collect())
        .unwrap_or_default()
}

/// `name` when `cols` has it, else `NULL`, for selecting columns a store added over time.
pub(super) fn col_or_null(cols: &[String], name: &str) -> String {
    if cols.iter().any(|c| c == name) {
        name.to_owned()
    } else {
        "NULL".to_owned()
    }
}

/// A store directory under an OS-specific base: `var` when set, else `fallback` under the home.
pub(super) fn base_dir(env: &Env, var: &str, fallback: &str) -> PathBuf {
    env.var(var)
        .map(PathBuf::from)
        .unwrap_or_else(|| env.home().join(fallback))
}

/// Decodes the `%XX` escapes of a URI or file name; a `%` not followed by two hex digits stays.
pub(super) fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let hex = |c: u8| (c as char).to_digit(16);
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2])) {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// What makes a cached file read stale: (mtime, size) of the file and of one optional
/// companion (a database's `-wal`).
pub(super) type Stamp = [(Option<SystemTime>, u64); 2];

/// The [`Stamp`] of `file` (and `companion`, when given and present); `None` when `file` is
/// missing.
pub(super) fn stamp(file: &Path, companion: Option<&Path>) -> Option<Stamp> {
    let meta = |p: &Path| fs::metadata(p).ok().map(|m| (m.modified().ok(), m.len()));
    Some([meta(file)?, companion.and_then(meta).unwrap_or((None, 0))])
}

/// A path, its stamp when loaded, and what was loaded (`None`: unreadable).
type Stamped<T> = (PathBuf, Stamp, Option<Arc<T>>);

/// Files an adapter loaded once per change rather than once per session file (a history
/// index, an editor database), keyed by path and [`Stamp`]. Holds the last `capacity` paths.
pub(super) struct StampCache<T> {
    entries: Mutex<Vec<Stamped<T>>>,
    capacity: usize,
}

impl<T> StampCache<T> {
    pub(super) const fn new(capacity: usize) -> Self {
        StampCache {
            entries: Mutex::new(Vec::new()),
            capacity,
        }
    }

    /// What `load` gave for `path` while its stamp is still `stamp`, else `load` run again
    /// (`None`: unreadable, cached too).
    pub(super) fn get(
        &self,
        path: &Path,
        stamp: Stamp,
        load: impl FnOnce() -> Option<T>,
    ) -> Option<Arc<T>> {
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, _, cached)) = entries.iter().find(|(p, s, _)| p == path && *s == stamp) {
            return cached.clone();
        }
        let loaded = load().map(Arc::new);
        entries.retain(|(p, _, _)| p != path);
        if entries.len() >= self.capacity {
            entries.remove(0);
        }
        entries.push((path.to_path_buf(), stamp, loaded.clone()));
        loaded
    }
}

/// Paths, without duplicates, keeping the first of each.
pub(super) fn dedup_paths(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = vec![];
    for p in paths {
        if !out.contains(&p) {
            out.push(p);
        }
    }
    out
}

/// A text value of a JSON tool result or content list: a string, `{"Text": s}`,
/// `{"type":"text","text": s}`, or an array of those, joined by newlines.
pub(super) fn text_of(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Array(items) => items
            .iter()
            .map(text_of)
            .filter(|t| !t.trim().is_empty())
            .collect::<Vec<_>>()
            .join("\n"),
        Value::Object(map) => ["Text", "text"]
            .iter()
            .find_map(|k| map.get(*k))
            .map(text_of)
            .unwrap_or_default(),
        _ => String::new(),
    }
}

/// A session's messages as an adapter builds them, numbered in order. Blank texts are dropped.
#[derive(Default)]
pub(super) struct Transcript {
    pub(super) messages: Vec<crate::model::Message>,
    /// Every model use, for [`by_use`].
    pub(super) model_uses: Vec<String>,
}

impl Transcript {
    /// Adds one message and returns its position, or `None` when the text is blank.
    pub(super) fn push(
        &mut self,
        role: Role,
        ts: Option<DateTime<Utc>>,
        model: Option<&str>,
        text: &str,
        files: Vec<PathBuf>,
    ) -> Option<usize> {
        if text.trim().is_empty() {
            return None;
        }
        self.messages.push(crate::model::Message {
            idx: self.messages.len() as u32,
            role,
            ts,
            model: model.map(str::to_owned),
            text: text.to_owned(),
            lang: None,
            files,
        });
        Some(self.messages.len() - 1)
    }

    /// Agent prose, split on fenced code blocks.
    pub(super) fn prose(&mut self, ts: Option<DateTime<Utc>>, model: Option<&str>, text: &str) {
        for (role, lang, body) in split_fences(text) {
            if let Some(i) = self.push(role, ts, model, &body, vec![]) {
                self.messages[i].lang = lang;
            }
        }
    }

    /// Appends more text (a tool's output) to the message at `i`.
    pub(super) fn append_to(&mut self, i: usize, more: &str) {
        if let Some(m) = self.messages.get_mut(i) {
            append(&mut m.text, more);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_decoding_keeps_what_is_not_an_escape() {
        assert_eq!(percent_decode("my%20app"), "my app");
        assert_eq!(percent_decode("trailing%41"), "trailingA");
        assert_eq!(percent_decode("%2Fhome"), "/home");
        assert_eq!(percent_decode("caf%C3%A9"), "café");
        // Not two hex digits: kept as is (a sign is no digit).
        assert_eq!(percent_decode("50%"), "50%");
        assert_eq!(percent_decode("a%4"), "a%4");
        assert_eq!(percent_decode("%+5x"), "%+5x");
        assert_eq!(percent_decode("%zz"), "%zz");
    }
}
