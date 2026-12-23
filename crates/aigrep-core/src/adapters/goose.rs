//! goose (`gse`): the SQLite store `<goose data>/sessions/sessions.db` (goose ≥ 1.10), plus the
//! legacy `*.jsonl` files beside it. goose imported the JSONL files into the database when it
//! created it but never deleted them, so a session can be in both: each copy is emitted with its
//! own store and the database's wins (higher priority).
//!
//! See `.scratch/aigrep/research/harness-store-goose.md`.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use chrono::{DateTime, NaiveDateTime, Utc};
use serde_json::Value;

use super::common::{
    append, base_dir, by_use, col_or_null, columns, dedup_paths, mtime, open_db, parse_ts, str_at,
    text_of, ParseErrors, Transcript, SUBAGENT_RESUME_OFF,
};
use super::{Adapter, AdapterWarning, Listing, Lost, Sink, StoreFile};
use crate::model::{
    AdapterInfo, Family, HarnessId, ResumeSpec, Role, Session, SessionKey, SessionKind, StoreDesc,
    Support,
};
use crate::Env;

pub struct Goose;

/// The newest `schema_version` this adapter was written against. Newer ones only add columns, so
/// they are still read, with a warning.
const SCHEMA: i64 = 18;

const RESUME: ResumeSpec = ResumeSpec::Command {
    template: "goose session --resume --session-id {id}",
    from_project: true,
};

static INFO: AdapterInfo = AdapterInfo {
    id: HarnessId::Gse,
    name: "goose",
    family: Family::Oss,
    support: Support::Partial,
    stores: &[
        StoreDesc {
            id: "db",
            label: "~/.local/share/goose/sessions/sessions.db",
            priority: 2,
            resume: RESUME,
        },
        StoreDesc {
            id: "legacy",
            label: "~/.local/share/goose/sessions/*.jsonl",
            priority: 1,
            resume: RESUME,
        },
    ],
};

/// goose's data dir (`Paths::data_dir()`): `$GOOSE_PATH_ROOT/data` when that is absolute, the XDG
/// data dir on Linux and macOS alike, `%APPDATA%\Block\goose\data` on Windows.
fn data_dirs(env: &Env) -> Vec<PathBuf> {
    let root = env
        .var("GOOSE_PATH_ROOT")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .map(|p| p.join("data"));
    let xdg = env
        .var("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| env.home().join(".local/share"));
    let mut dirs: Vec<PathBuf> = root.into_iter().collect();
    dirs.push(xdg.join("goose"));
    dirs.push(base_dir(env, "APPDATA", "AppData/Roaming").join("Block/goose/data"));
    dedup_paths(dirs)
}

impl Adapter for Goose {
    fn info(&self) -> &'static AdapterInfo {
        &INFO
    }

    fn discover(&self, env: &Env, listing: &Listing) -> Vec<StoreFile> {
        let mut dbs = vec![];
        let mut legacy = vec![];
        for dir in data_dirs(env) {
            let dir = dir.join("sessions");
            let db = dir.join("sessions.db");
            if db.is_file() {
                dbs.push(StoreFile::sqlite(db, "db"));
            }
            legacy.extend(
                listing
                    .entries(&dir)
                    .into_iter()
                    .filter(|p| p.extension().is_some_and(|e| e == "jsonl") && p.is_file())
                    .map(|p| StoreFile::file(p, "legacy")),
            );
        }
        dbs.into_iter().chain(legacy).collect()
    }

    fn read(&self, file: &StoreFile, _env: &Env, out: &mut dyn Sink) {
        if file.sqlite {
            read_db(file, out);
        } else {
            read_jsonl(file, out);
        }
    }
}

/// SQLite `CURRENT_TIMESTAMP` text (`YYYY-MM-DD HH:MM:SS`, UTC), or RFC 3339.
fn sql_ts(text: &str) -> Option<DateTime<Utc>> {
    NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M:%S")
        .ok()
        .map(|t| t.and_utc())
        .or_else(|| parse_ts(text))
}

/// A `messages` row: id, role, content JSON, created (epoch seconds), metadata JSON.
type MessageRow = (i64, String, String, Option<i64>, Option<String>);

struct Head {
    id: String,
    title: Option<String>,
    kind: Option<String>,
    project: Option<String>,
    created: Option<DateTime<Utc>>,
    updated: Option<DateTime<Utc>>,
    model: Option<String>,
    parent: Option<String>,
}

fn read_db(file: &StoreFile, out: &mut dyn Sink) {
    let Some(conn) = open_db(file, out) else {
        return;
    };
    let cols = columns(&conn, "sessions");
    if cols.is_empty() || columns(&conn, "messages").is_empty() {
        return out.warning(
            AdapterWarning::UnknownSchema {
                version: "goose database without sessions/messages tables".into(),
            },
            Lost::Unknown,
        );
    }
    let version: i64 = conn
        .query_row("SELECT MAX(version) FROM schema_version", [], |r| {
            r.get::<_, Option<i64>>(0)
        })
        .ok()
        .flatten()
        .unwrap_or(0);
    let mut errors = ParseErrors::default();
    let read = read_sessions(&conn, &cols, file, &mut errors, out);
    if version > SCHEMA {
        // A newer schema can keep its sessions elsewhere: finding none proves nothing.
        let lost = Lost::unless(read.as_ref().is_ok_and(|n| *n > 0));
        out.warning(
            AdapterWarning::UnknownSchema {
                version: format!("goose schema {version}"),
            },
            lost,
        );
    }
    if let Err(e) = read {
        out.warning(
            AdapterWarning::UnknownSchema {
                version: format!("goose schema {version}: {e}"),
            },
            Lost::Unknown,
        );
    }
    // A message that isn't JSON is left out of its session, never the session.
    errors.report(Lost::Nothing, out);
}

/// Gives every session; returns how many the database holds, hidden ones included.
fn read_sessions(
    conn: &rusqlite::Connection,
    cols: &[String],
    file: &StoreFile,
    errors: &mut ParseErrors,
    out: &mut dyn Sink,
) -> rusqlite::Result<usize> {
    let c = |n| col_or_null(cols, n);
    let sql = format!(
        "SELECT id, {}, {}, {}, working_dir, created_at, updated_at, {}, {} FROM sessions ORDER BY id",
        c("name"),
        c("description"),
        c("session_type"),
        c("model_config_json"),
        c("parent_session_id"),
    );
    let heads: Vec<Head> = conn
        .prepare(&sql)?
        .query_map([], |r| {
            let name: Option<String> = r.get(1)?;
            let description: Option<String> = r.get(2)?;
            let model: Option<String> = r.get(7)?;
            Ok(Head {
                id: r.get(0)?,
                title: name
                    .filter(|n| !n.is_empty())
                    .or(description.filter(|d| !d.is_empty())),
                kind: r.get(3)?,
                project: r.get(4)?,
                created: r.get::<_, Option<String>>(5)?.as_deref().and_then(sql_ts),
                updated: r.get::<_, Option<String>>(6)?.as_deref().and_then(sql_ts),
                model: model
                    .and_then(|m| serde_json::from_str::<Value>(&m).ok())
                    .and_then(|m| str_at(&m, "model_name").map(str::to_owned)),
                parent: r.get(8)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    let mut messages = conn.prepare(&format!(
        "SELECT id, role, content_json, created_timestamp, {} FROM messages
         WHERE session_id = ?1 ORDER BY created_timestamp, id",
        col_or_null(&columns(conn, "messages"), "metadata_json"),
    ))?;
    let found = heads.len();
    for head in heads {
        if head.kind.as_deref() == Some("hidden") {
            continue;
        }
        let rows: Vec<MessageRow> = messages
            .query_map([&head.id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
            })?
            .collect::<rusqlite::Result<_>>()?;
        let mut b = Builder::default();
        for (row, role, content, created, metadata) in rows {
            let content = match serde_json::from_str::<Value>(&content) {
                Ok(c) => c,
                Err(e) => {
                    errors.add(|| format!("{} message {row}: {e}", head.id));
                    continue;
                }
            };
            let metadata = metadata.and_then(|m| serde_json::from_str(&m).ok());
            let ts = created.and_then(|s| DateTime::from_timestamp(s, 0));
            b.message(&role, &content, metadata.as_ref(), ts);
        }
        out.session(session(head, b, file));
    }
    Ok(found)
}

/// A pre-1.10 session file: a metadata line, then one message object per line.
fn read_jsonl(file: &StoreFile, out: &mut dyn Sink) {
    let text = match fs::read_to_string(&file.path) {
        Ok(t) => t,
        Err(e) => {
            return out.warning(
                AdapterWarning::StoreUnreadable {
                    path: file.path.clone(),
                    why: e.to_string(),
                },
                Lost::Unknown,
            )
        }
    };
    let name = file_name(&file.path);
    let mut errors = ParseErrors::default();
    let mut lines = text
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty());
    let Some((_, first)) = lines.next() else {
        return;
    };
    let meta: Value = match serde_json::from_str(first) {
        Ok(v) => v,
        Err(e) => {
            errors.add(|| format!("{name}:1: {e}"));
            return errors.report(Lost::Unknown, out);
        }
    };
    let mut b = Builder::default();
    for (n, line) in lines {
        let message: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(e) => {
                errors.add(|| format!("{name}:{}: {e}", n + 1));
                continue;
            }
        };
        let ts = message
            .get("created")
            .and_then(Value::as_i64)
            .and_then(|s| DateTime::from_timestamp(s, 0));
        b.message(
            str_at(&message, "role").unwrap_or_default(),
            message.get("content").unwrap_or(&Value::Null),
            message.get("metadata"),
            ts,
        );
    }
    let ts = |k: &str| str_at(&meta, k).and_then(sql_ts);
    let head = Head {
        id: file
            .path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        title: str_at(&meta, "description")
            .filter(|d| !d.is_empty())
            .map(str::to_owned),
        kind: None,
        project: str_at(&meta, "working_dir").map(str::to_owned),
        created: ts("created_at"),
        updated: None,
        model: None,
        parent: None,
    };
    out.session(session(head, b, file));
    errors.report(Lost::Nothing, out);
}

/// Builds the transcript from content blocks, attaching each tool response to its request.
#[derive(Default)]
struct Builder {
    t: Transcript,
    /// tool request id → message position.
    calls: HashMap<String, usize>,
    first: Option<DateTime<Utc>>,
    last: Option<DateTime<Utc>>,
}

impl Builder {
    fn message(
        &mut self,
        role: &str,
        content: &Value,
        metadata: Option<&Value>,
        ts: Option<DateTime<Utc>>,
    ) {
        if role != "user" && role != "assistant" {
            return;
        }
        // Compaction summaries and agent-only context are not part of the conversation.
        if metadata
            .and_then(|m| m.get("userVisible"))
            .and_then(Value::as_bool)
            == Some(false)
        {
            return;
        }
        if ts.is_some() {
            self.first = self.first.min(ts).or(ts);
            self.last = self.last.max(ts);
        }
        let model = metadata.and_then(|m| m.get("inference")).and_then(|i| {
            str_at(i, "resolvedModel")
                .or_else(|| str_at(i, "requestedModel"))
                .map(str::to_owned)
        });
        if role == "assistant" {
            if let Some(m) = &model {
                self.t.model_uses.push(m.clone());
            }
        }
        let model = model.as_deref();
        let empty = vec![];
        for block in content.as_array().unwrap_or(&empty) {
            match str_at(block, "type") {
                Some("text") => {
                    let text = str_at(block, "text").unwrap_or_default();
                    if role == "user" {
                        self.t.push(Role::User, ts, None, text, vec![]);
                    } else {
                        self.t.prose(ts, model, text);
                    }
                }
                Some("toolRequest") => {
                    let call = block
                        .get("toolCall")
                        .and_then(|c| c.get("value"))
                        .unwrap_or(&Value::Null);
                    let (role, text, files) = tool(call);
                    if let Some(i) = self.t.push(role, ts, model, &text, files) {
                        if let Some(id) = str_at(block, "id") {
                            self.calls.insert(id.to_owned(), i);
                        }
                    }
                }
                Some("toolResponse") => {
                    let id = str_at(block, "id").unwrap_or_default();
                    let value = block
                        .get("toolResult")
                        .and_then(|r| r.get("value"))
                        .unwrap_or(&Value::Null);
                    let output = match value.get("content") {
                        Some(content) => text_of(content),
                        None => text_of(value),
                    };
                    if let Some(&i) = self.calls.get(id) {
                        self.t.append_to(i, &output);
                    }
                }
                _ => {} // thinking, images, confirmations, notifications
            }
        }
    }
}

/// One tool request: its role, its text and the files it touched. Tool names are
/// `<extension>__<tool>`; the developer extension's tools get their own roles.
fn tool(call: &Value) -> (Role, String, Vec<PathBuf>) {
    let full = str_at(call, "name").unwrap_or("tool");
    let args = call.get("arguments").unwrap_or(&Value::Null);
    let arg = |k: &str| str_at(args, k).unwrap_or_default();
    let path = str_at(args, "path").map(PathBuf::from);
    let files = || path.clone().into_iter().collect::<Vec<_>>();
    let short = full.strip_prefix("developer__");
    let diff = |before: &str, after: &str| {
        let mut text = arg("path").to_owned();
        for l in before.lines() {
            append(&mut text, &format!("-{l}"));
        }
        for l in after.lines() {
            append(&mut text, &format!("+{l}"));
        }
        text
    };
    let with_path = |body: &str| {
        let mut text = arg("path").to_owned();
        append(&mut text, body);
        text
    };
    match (short, arg("command")) {
        (Some("shell"), command) => (Role::Shell, command.to_owned(), vec![]),
        (Some("edit"), _) => (Role::Diff, diff(arg("before"), arg("after")), files()),
        (Some("write"), _) => (Role::Code, with_path(arg("content")), files()),
        (Some("text_editor"), "str_replace") => {
            (Role::Diff, diff(arg("old_str"), arg("new_str")), files())
        }
        (Some("text_editor"), "write") => (Role::Code, with_path(arg("file_text")), files()),
        (Some("text_editor"), "insert") => (Role::Diff, diff("", arg("new_str")), files()),
        _ => {
            let name = short.unwrap_or(full);
            let values: Vec<&str> = match args {
                Value::Object(map) => map.values().filter_map(Value::as_str).collect(),
                _ => vec![],
            };
            let text = format!("{name} {}", values.join(" ")).trim_end().to_owned();
            (Role::Tool, text, files())
        }
    }
}

fn session(head: Head, b: Builder, file: &StoreFile) -> Session {
    let started = head
        .created
        .or(b.first)
        .unwrap_or_else(|| mtime(&file.path));
    // `updated_at` also moves on metadata edits; the last message is the better end.
    let updated = b.last.or(head.updated).unwrap_or(started).max(started);
    let mut models = by_use(&b.t.model_uses);
    if models.is_empty() {
        models.extend(head.model);
    }
    let parent = head.parent.filter(|p| !p.is_empty()).map(|id| SessionKey {
        harness: HarnessId::Gse,
        id,
    });
    let subagent = parent.is_some() || head.kind.as_deref() == Some("sub_agent");
    Session {
        key: SessionKey {
            harness: HarnessId::Gse,
            id: head.id,
        },
        synthetic_id: false,
        store: file.store,
        source_path: file.path.clone(),
        project: head.project.filter(|p| !p.is_empty()).map(PathBuf::from),
        title: head.title,
        branch: None, // goose records no branch
        models,
        started,
        updated,
        kind: if subagent {
            SessionKind::Subagent
        } else {
            SessionKind::Main
        },
        resume_off: subagent.then(|| SUBAGENT_RESUME_OFF.to_owned()),
        parent,
        forked_from: None,
        imported_from: None,
        messages: b.t.messages,
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
