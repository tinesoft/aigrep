//! Antigravity (`agy`): three roots under `~/.gemini/` (the `agy` CLI, the desktop app and the
//! legacy IDE), each with `conversations/` and `brain/`. A session is read from the first of
//! these that exists: the readable transcript `brain/<id>/.system_generated/logs/transcript_full.jsonl`
//! (or `transcript.jsonl`), the SQLite step store `conversations/<id>.db` (protobuf payloads,
//! decoded without a schema), or the legacy `conversations/<id>.pb`, which is AES-encrypted and
//! only counted as an `Encrypted` warning, never decrypted.
//!
//! See `.scratch/aigrep/research/harness-store-antigravity.md`. Field numbers in the step
//! payloads are reverse-engineered (third-party exporters) and may change.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use chrono::{DateTime, TimeZone, Utc};
use rusqlite::{Connection, OpenFlags};
use serde_json::Value;

use super::common::{between, mtime, parse_ts, split_fences, str_at, ParseErrors};
use super::tool_calls::{args_value, tool_call};
use super::{Adapter, AdapterWarning, Listing, Lost, Sink, StoreFile};
use crate::model::{
    AdapterInfo, Family, HarnessId, Message, ResumeSpec, Role, Session, SessionKey, SessionKind,
    StoreDesc, Support,
};
use crate::Env;

pub struct Antigravity;

const APP_ONLY: ResumeSpec = ResumeSpec::Unavailable {
    reason: "desktop sessions reopen in the app only · or /resume → Other in agy",
};

static INFO: AdapterInfo = AdapterInfo {
    id: HarnessId::Agy,
    name: "Antigravity",
    family: Family::Google,
    support: Support::Partial,
    stores: &[
        StoreDesc {
            id: "cli",
            label: "~/.gemini/antigravity-cli",
            priority: 3,
            resume: ResumeSpec::Command {
                template: "agy --conversation {id}",
                from_project: true,
            },
        },
        StoreDesc {
            id: "app",
            label: "~/.gemini/antigravity",
            priority: 2,
            resume: APP_ONLY,
        },
        StoreDesc {
            id: "ide",
            label: "~/.gemini/antigravity-ide (IDE ≤ 2.5)",
            priority: 1,
            resume: APP_ONLY,
        },
    ],
};

/// (root folder under `~/.gemini`, store id), newest surface first.
const ROOTS: &[(&str, &str)] = &[
    ("antigravity-cli", "cli"),
    ("antigravity", "app"),
    ("antigravity-ide", "ide"),
];

/// Step types of the `.db` step store (reverse-engineered).
const USER_STEP: i64 = 14;
const PLANNER_STEP: i64 = 15;
const TOOL_STEPS: &[i64] = &[5, 7, 8, 9, 21, 23, 28, 81, 82, 90];
/// Prefixes of tool results that are themselves encrypted.
const ENCRYPTED_MAGIC: &[&[u8]] = &[
    &[0x01, 0xbe, 0x3e, 0xf6, 0xfb],
    &[0x01, 0x72, 0xc8, 0xda, 0x7c],
];

impl Adapter for Antigravity {
    fn info(&self) -> &'static AdapterInfo {
        &INFO
    }

    fn discover(&self, env: &Env, listing: &Listing) -> Vec<StoreFile> {
        let mut out = vec![];
        for (dir, store) in ROOTS {
            let root = env.home().join(".gemini").join(dir);
            let conversations = root.join("conversations");
            let mut ids = BTreeSet::new();
            for path in listing.entries(&conversations) {
                let ext = path.extension().and_then(|e| e.to_str());
                if matches!(ext, Some("db" | "pb")) {
                    if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                        ids.insert(stem.to_owned());
                    }
                }
            }
            for path in listing.entries(&root.join("brain")) {
                if path.is_dir() {
                    if let Some(name) = path.file_name().and_then(|s| s.to_str()) {
                        ids.insert(name.to_owned());
                    }
                }
            }
            for id in ids {
                let logs = root.join("brain").join(&id).join(".system_generated/logs");
                let first = listing.first_file([
                    logs.join("transcript_full.jsonl"),
                    logs.join("transcript.jsonl"),
                    conversations.join(format!("{id}.db")),
                    conversations.join(format!("{id}.pb")),
                ]);
                out.extend(
                    first.map(|p| match p.extension().is_some_and(|e| e == "db") {
                        true => StoreFile::sqlite(p, store),
                        false => StoreFile::file(p, store),
                    }),
                );
            }
        }
        out
    }

    fn read(&self, file: &StoreFile, _env: &Env, out: &mut dyn Sink) {
        match file.path.extension().and_then(|e| e.to_str()) {
            Some("jsonl") => read_transcript(file, out),
            Some("db") => read_db(file, out),
            // Legacy conversations are AES-256-GCM-encrypted: counted, never decrypted.
            _ => out.warning(AdapterWarning::Encrypted { count: 1 }, Lost::Unknown),
        }
    }
}

/// `file:///home/u/p` → `/home/u/p`; `file:///C:/x` → `C:/x`. Other strings are taken as paths.
pub(super) fn file_uri_path(uri: &str) -> PathBuf {
    let Some(rest) = uri.strip_prefix("file://") else {
        return PathBuf::from(uri);
    };
    let mut bytes = vec![];
    let raw = rest.as_bytes();
    let mut i = 0;
    while i < raw.len() {
        let hex = raw
            .get(i + 1..i + 3)
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match (raw[i], hex) {
            (b'%', Some(b)) => {
                bytes.push(b);
                i += 3;
            }
            (b, _) => {
                bytes.push(b);
                i += 1;
            }
        }
    }
    let path = String::from_utf8_lossy(&bytes).into_owned();
    let is_drive = |s: &str| {
        let b = s.as_bytes();
        b.len() >= 3 && b[0] == b'/' && b[1].is_ascii_alphabetic() && b[2] == b':'
    };
    if is_drive(&path) {
        PathBuf::from(&path[1..])
    } else {
        PathBuf::from(path)
    }
}

/// The store root a file belongs to (`<root>/conversations/x.db`, `<root>/brain/<id>/…`).
fn root_of(path: &Path) -> Option<&Path> {
    path.ancestors()
        .find(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n == "brain" || n == "conversations")
        })
        .and_then(Path::parent)
}

/// The workspace `cache/last_conversations.json` records for this id (workspace → latest id).
fn last_workspace(root: &Path, id: &str) -> Option<PathBuf> {
    let text = fs::read_to_string(root.join("cache/last_conversations.json")).ok()?;
    let map: Value = serde_json::from_str(&text).ok()?;
    map.as_object()?.iter().find_map(|(workspace, v)| {
        let hit = match v {
            Value::String(s) => s == id,
            other => other.to_string().contains(id),
        };
        hit.then(|| file_uri_path(workspace))
    })
}

struct Builder {
    messages: Vec<Message>,
    times: Vec<DateTime<Utc>>,
}

impl Builder {
    fn new() -> Self {
        Builder {
            messages: vec![],
            times: vec![],
        }
    }

    fn push(
        &mut self,
        role: Role,
        ts: Option<DateTime<Utc>>,
        text: &str,
        lang: Option<String>,
        files: Vec<PathBuf>,
    ) {
        let text = text.trim_matches('\n');
        if text.trim().is_empty() {
            return;
        }
        self.messages.push(Message {
            idx: self.messages.len() as u32,
            role,
            ts,
            model: None,
            text: text.to_owned(),
            lang,
            files,
        });
    }

    fn agent(&mut self, ts: Option<DateTime<Utc>>, text: &str) {
        for (role, lang, body) in split_fences(text) {
            self.push(role, ts, &body, lang, vec![]);
        }
    }

    fn finish(self, id: String, file: &StoreFile, project: Option<PathBuf>) -> Option<Session> {
        if self.messages.is_empty() {
            return None;
        }
        let fallback = mtime(&file.path);
        let started = self.times.iter().min().copied().unwrap_or(fallback);
        let updated = self.times.iter().max().copied().unwrap_or(fallback);
        let title = self
            .messages
            .iter()
            .find(|m| m.role == Role::User)
            .and_then(|m| m.text.lines().find(|l| !l.trim().is_empty()))
            .map(|l| l.trim().chars().take(100).collect());
        Some(Session {
            key: SessionKey {
                harness: HarnessId::Agy,
                id,
            },
            synthetic_id: false,
            store: file.store,
            source_path: file.path.clone(),
            project,
            title,
            branch: None,
            models: vec![],
            started,
            updated,
            kind: SessionKind::Main,
            parent: None,
            forked_from: None,
            imported_from: None,
            resume_off: None,
            messages: self.messages,
        })
    }
}

fn read_transcript(file: &StoreFile, out: &mut dyn Sink) {
    // brain/<id>/.system_generated/logs/<transcript>
    let Some(id) = file
        .path
        .ancestors()
        .nth(3)
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .map(str::to_owned)
    else {
        return;
    };
    let text = match fs::read(&file.path) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(e) => {
            out.warning(
                AdapterWarning::StoreUnreadable {
                    path: file.path.clone(),
                    why: e.to_string(),
                },
                Lost::Unknown,
            );
            return;
        }
    };
    let name = file.path.file_name().unwrap_or_default().to_string_lossy();
    let mut errors = ParseErrors::default();
    let mut b = Builder::new();
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    for (n, line) in lines.iter().enumerate() {
        let step: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            // The CLI appends while running: a partial last line is expected.
            Err(_) if n + 1 == lines.len() && !text.ends_with('\n') => continue,
            Err(e) => {
                errors.add(|| format!("{name} line {}: {e}", n + 1));
                continue;
            }
        };
        if !step.is_object() {
            errors.add(|| format!("{name} line {}: not a step object", n + 1));
            continue;
        }
        transcript_step(&step, &mut b);
    }
    let project = root_of(&file.path).and_then(|root| last_workspace(root, &id));
    let session = b.finish(id, file, project);
    errors.report(Lost::unless(session.is_some()), out);
    if let Some(session) = session {
        out.session(session);
    }
}

fn transcript_step(step: &Value, b: &mut Builder) {
    let ts = str_at(step, "created_at")
        .or_else(|| str_at(step, "createdAt"))
        .and_then(parse_ts);
    if let Some(t) = ts {
        b.times.push(t);
    }
    let kind = str_at(step, "type").unwrap_or_default();
    let kind = kind.strip_prefix("CORTEX_STEP_TYPE_").unwrap_or(kind);
    let content = str_at(step, "content")
        .or_else(|| str_at(step, "response"))
        .unwrap_or_default();
    match kind {
        "USER_INPUT" => {
            let text = between(content, "<USER_REQUEST>", "</USER_REQUEST>").unwrap_or(content);
            b.push(Role::User, ts, text.trim(), None, vec![]);
        }
        "PLANNER_RESPONSE" => {
            b.agent(ts, content);
            let calls = step.get("toolCalls").and_then(Value::as_array);
            for call in calls.into_iter().flatten() {
                let name = str_at(call, "name").unwrap_or("tool");
                let args = args_value(call.get("args").or_else(|| call.get("argumentsJson")));
                let c = tool_call(name, &args);
                b.push(c.role, ts, &c.text, None, c.files);
            }
        }
        "SYSTEM_MESSAGE" => {}
        _ => b.push(Role::Tool, ts, content, None, vec![]),
    }
}

fn read_db(file: &StoreFile, out: &mut dyn Sink) {
    let opened = match &file.snapshot {
        // The snapshot is aigrep's own copy: opening it read-write lets SQLite replay its WAL.
        Some(copy) => Connection::open_with_flags(copy, OpenFlags::SQLITE_OPEN_READ_WRITE),
        None => Connection::open_with_flags(&file.path, OpenFlags::SQLITE_OPEN_READ_ONLY),
    };
    let unreadable = |out: &mut dyn Sink, e: rusqlite::Error| {
        out.warning(
            AdapterWarning::StoreUnreadable {
                path: file.path.clone(),
                why: e.to_string(),
            },
            Lost::Unknown,
        )
    };
    let conn = match opened {
        Ok(c) => c,
        Err(e) => return unreadable(out, e),
    };
    let tables: Vec<String> = match conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
        .and_then(|mut s| s.query_map([], |r| r.get(0))?.collect())
    {
        Ok(t) => t,
        Err(e) => return unreadable(out, e),
    };
    // A deleted conversation can be recreated as an empty, schema-less file: nothing to read.
    if tables.is_empty() {
        return;
    }
    // The steps table is found by its columns, not its name.
    let steps = tables.iter().find(|t| {
        let cols: Vec<String> = conn
            .prepare(&format!(
                "SELECT name FROM pragma_table_info('{}')",
                t.replace('\'', "''")
            ))
            .and_then(|mut s| s.query_map([], |r| r.get(0))?.collect())
            .unwrap_or_default();
        cols.iter().any(|c| c == "step_type") && cols.iter().any(|c| c == "step_payload")
    });
    let Some(steps) = steps else {
        out.warning(
            AdapterWarning::UnknownSchema {
                version: "antigravity database without a steps table".into(),
            },
            Lost::Unknown,
        );
        return;
    };
    let rows: Vec<(i64, Option<Vec<u8>>)> = match conn
        .prepare(&format!(
            "SELECT step_type, step_payload FROM \"{}\" ORDER BY rowid",
            steps.replace('"', "\"\"")
        ))
        .and_then(|mut s| s.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect())
    {
        Ok(rows) => rows,
        Err(e) => {
            out.warning(
                AdapterWarning::UnknownSchema {
                    version: format!("antigravity steps table: {e}"),
                },
                Lost::Unknown,
            );
            return;
        }
    };
    let name = file.path.file_name().unwrap_or_default().to_string_lossy();
    let mut errors = ParseErrors::default();
    let mut b = Builder::new();
    for (n, (kind, payload)) in rows.iter().enumerate() {
        let payload = payload.as_deref().unwrap_or_default();
        if fields(payload).is_none() {
            errors.add(|| format!("{name} step {n}: undecodable payload"));
            continue;
        }
        let ts = step_time(payload);
        if let Some(t) = ts {
            b.times.push(t);
        }
        match *kind {
            USER_STEP => {
                if let Some(text) =
                    string_at(payload, &[19, 2]).or_else(|| string_at(payload, &[19, 1]))
                {
                    b.push(Role::User, ts, text.trim(), None, vec![]);
                }
            }
            PLANNER_STEP => {
                if let Some(text) =
                    string_at(payload, &[20, 1]).or_else(|| string_at(payload, &[20, 8]))
                {
                    b.agent(ts, &text);
                }
            }
            k if TOOL_STEPS.contains(&k) => {
                let mut strings = vec![];
                collect_strings(payload, &mut strings, 0);
                b.push(Role::Tool, ts, &strings.join(" "), None, vec![]);
            }
            _ => {}
        }
    }
    let project: Option<PathBuf> = conn
        .query_row(
            "SELECT data FROM trajectory_metadata_blob WHERE id = 'main'",
            [],
            |r| r.get::<_, Vec<u8>>(0),
        )
        .ok()
        .and_then(|blob| {
            let mut strings = vec![];
            collect_strings(&blob, &mut strings, 0);
            strings.into_iter().find(|s| s.starts_with("file://"))
        })
        .map(|uri| file_uri_path(&uri));
    let id = file
        .path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let session = b.finish(id, file, project);
    errors.report(Lost::unless(session.is_some()), out);
    if let Some(session) = session {
        out.session(session);
    }
}

// --- a schema-less protobuf walker --------------------------------------------------------

enum Field<'a> {
    Varint(u64),
    Bytes(&'a [u8]),
    Fixed,
}

fn varint(buf: &[u8], pos: &mut usize) -> Option<u64> {
    let mut v = 0u64;
    for shift in (0..64).step_by(7) {
        let b = *buf.get(*pos)?;
        *pos += 1;
        v |= u64::from(b & 0x7f) << shift;
        if b & 0x80 == 0 {
            return Some(v);
        }
    }
    None
}

/// Every field of a protobuf message, or `None` if `buf` is not one.
fn fields(buf: &[u8]) -> Option<Vec<(u64, Field<'_>)>> {
    let mut out = vec![];
    let mut pos = 0;
    while pos < buf.len() {
        let tag = varint(buf, &mut pos)?;
        let number = tag >> 3;
        if number == 0 {
            return None;
        }
        let field = match tag & 7 {
            0 => Field::Varint(varint(buf, &mut pos)?),
            1 | 5 => {
                pos += if tag & 7 == 1 { 8 } else { 4 };
                if pos > buf.len() {
                    return None;
                }
                Field::Fixed
            }
            2 => {
                let len = usize::try_from(varint(buf, &mut pos)?).ok()?;
                let end = pos.checked_add(len).filter(|e| *e <= buf.len())?;
                let bytes = &buf[pos..end];
                pos = end;
                Field::Bytes(bytes)
            }
            _ => return None,
        };
        out.push((number, field));
    }
    Some(out)
}

fn bytes_at<'a>(buf: &'a [u8], path: &[u32]) -> Option<&'a [u8]> {
    let (first, rest) = path.split_first()?;
    let inner = fields(buf)?.into_iter().find_map(|(n, f)| match f {
        Field::Bytes(b) if n == u64::from(*first) => Some(b),
        _ => None,
    })?;
    if rest.is_empty() {
        Some(inner)
    } else {
        bytes_at(inner, rest)
    }
}

fn string_at(buf: &[u8], path: &[u32]) -> Option<String> {
    let s = std::str::from_utf8(bytes_at(buf, path)?).ok()?;
    (!s.trim().is_empty()).then(|| s.to_owned())
}

/// Field 5 → 1 is a `Timestamp { seconds = 1, nanos = 2 }`.
fn step_time(payload: &[u8]) -> Option<DateTime<Utc>> {
    let ts = bytes_at(payload, &[5, 1])?;
    let (mut secs, mut nanos) = (None, 0);
    for (n, f) in fields(ts)? {
        match (n, f) {
            (1, Field::Varint(v)) => secs = i64::try_from(v).ok(),
            (2, Field::Varint(v)) => nanos = u32::try_from(v).unwrap_or(0),
            _ => {}
        }
    }
    Utc.timestamp_opt(secs?, nanos).single()
}

/// Text: valid UTF-8 without control bytes other than tab, newline and carriage return.
/// Nested messages nearly always hold such bytes (tags, lengths, small varints).
fn as_text(b: &[u8]) -> Option<&str> {
    if b.iter()
        .any(|c| *c < 0x09 || (*c > 0x0a && *c != 0x0d && *c < 0x20))
    {
        return None;
    }
    std::str::from_utf8(b).ok()
}

/// The readable strings of a message, depth first, skipping encrypted blobs.
fn collect_strings(buf: &[u8], out: &mut Vec<String>, depth: usize) {
    if depth > 16 {
        return;
    }
    for (_, f) in fields(buf).unwrap_or_default() {
        let Field::Bytes(b) = f else { continue };
        if b.is_empty() || ENCRYPTED_MAGIC.iter().any(|m| b.starts_with(m)) {
            continue;
        }
        match as_text(b) {
            Some(s) if !s.trim().is_empty() => out.push(s.trim().to_owned()),
            Some(_) => {}
            None => collect_strings(b, out, depth + 1),
        }
    }
}
