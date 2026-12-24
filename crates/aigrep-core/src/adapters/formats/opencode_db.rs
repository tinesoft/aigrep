//! The opencode session format, shared by opencode (`opc`) and Kilo Code (`kil`).
//!
//! One database can hold two schema generations (see
//! `.scratch/aigrep/research/harness-store-opencode.md`): v2 tables (`session_v2`,
//! `session_message`, `session_part`) and the v1 tables they were migrated from (`session`,
//! `message`, `part`), which opencode never drops. Both keep the same session ids, so v2 is read
//! first and v1 only adds the sessions v2 lacks. The legacy JSON storage holds the same v1 JSON
//! objects, one per file; [`v1_session`] maps them too.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use rusqlite::{Connection, OpenFlags};
use serde_json::Value;

use crate::adapters::common::{
    append, by_use, mtime, split_fences, str_at, ParseErrors, SUBAGENT_RESUME_OFF,
};
use crate::adapters::{AdapterWarning, Lost, Sink, StoreFile};
use crate::model::{HarnessId, Message, Role, Session, SessionKey, SessionKind};

/// Where the sessions read from one store go.
pub(in crate::adapters) struct Target<'a> {
    pub harness: HarnessId,
    pub store: &'static str,
    pub source_path: &'a Path,
}

/// The session fields every generation records, in its own shape. Times are epoch ms.
pub(in crate::adapters) struct Head {
    pub id: String,
    pub parent: Option<String>,
    pub project: Option<String>,
    pub title: Option<String>,
    pub created: Option<i64>,
    pub updated: Option<i64>,
    /// The session's own model, used when no message names one.
    pub model: Option<String>,
}

/// Reads every session of an opencode database (from the core's snapshot copy).
pub(in crate::adapters) fn read_db(file: &StoreFile, harness: HarnessId, out: &mut dyn Sink) {
    let opened = match &file.snapshot {
        // The snapshot is aigrep's own copy: opening it read-write lets SQLite replay its WAL.
        Some(copy) => Connection::open_with_flags(copy, OpenFlags::SQLITE_OPEN_READ_WRITE),
        None => Connection::open_with_flags(&file.path, OpenFlags::SQLITE_OPEN_READ_ONLY),
    };
    let conn = match opened {
        Ok(conn) => conn,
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
    let tables: HashSet<String> = match conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table'")
        .and_then(|mut s| s.query_map([], |r| r.get(0))?.collect())
    {
        Ok(tables) => tables,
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
    let has = |names: &[&str]| names.iter().all(|n| tables.contains(*n));
    let v2 = has(&["session_v2", "session_message"]);
    let v1 = has(&["session", "message", "part"]);
    if !v2 && !v1 {
        out.warning(
            AdapterWarning::UnknownSchema {
                version: "opencode database without session tables".into(),
            },
            Lost::Unknown,
        );
        return;
    }
    let target = Target {
        harness,
        store: file.store,
        source_path: &file.path,
    };
    let worktrees = worktrees(&conn);
    let mut ctx = Ctx {
        conn: &conn,
        target: &target,
        worktrees: &worktrees,
        errors: ParseErrors::default(),
        seen: HashSet::new(),
        parts_v2: tables.contains("session_part"),
    };
    if v2 {
        if let Err(e) = ctx.read_v2(out) {
            out.warning(
                AdapterWarning::UnknownSchema {
                    version: format!("opencode v2 tables: {e}"),
                },
                Lost::Unknown,
            );
        }
    }
    if v1 {
        if let Err(e) = ctx.read_v1(out) {
            out.warning(
                AdapterWarning::UnknownSchema {
                    version: format!("opencode v1 tables: {e}"),
                },
                Lost::Unknown,
            );
        }
    }
    // A message or a part that isn't JSON is left out of its session, never the session.
    ctx.errors.report(Lost::Nothing, out);
}

/// project id → worktree, the fallback for sessions with an empty directory.
fn worktrees(conn: &Connection) -> HashMap<String, String> {
    conn.prepare("SELECT id, worktree FROM project")
        .and_then(|mut s| {
            s.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<rusqlite::Result<_>>()
        })
        .unwrap_or_default()
}

struct Ctx<'a> {
    conn: &'a Connection,
    target: &'a Target<'a>,
    worktrees: &'a HashMap<String, String>,
    errors: ParseErrors,
    /// Session ids already read from the newer generation.
    seen: HashSet<String>,
    parts_v2: bool,
}

/// A JSON column, or `None` (counted as a parse error) when it doesn't parse.
fn json(text: &str, what: &str, errors: &mut ParseErrors) -> Option<Value> {
    match serde_json::from_str(text) {
        Ok(v) => Some(v),
        Err(e) => {
            errors.add(|| format!("{what}: {e}"));
            None
        }
    }
}

impl Ctx<'_> {
    fn project(&self, directory: Option<String>, project_id: Option<String>) -> Option<String> {
        directory
            .filter(|d| !d.is_empty())
            .or_else(|| project_id.and_then(|p| self.worktrees.get(&p).cloned()))
    }

    fn read_v2(&mut self, out: &mut dyn Sink) -> rusqlite::Result<()> {
        let mut sessions = self.conn.prepare(
            "SELECT id, parent_id, directory, project_id, title, model, time_created, time_updated
             FROM session_v2 ORDER BY time_created, id",
        )?;
        let rows: Vec<(Head, Option<String>)> = sessions
            .query_map([], |r| {
                Ok((
                    Head {
                        id: r.get(0)?,
                        parent: r.get(1)?,
                        project: r.get(2)?,
                        title: r.get(4)?,
                        created: r.get(6)?,
                        updated: r.get(7)?,
                        model: r
                            .get::<_, Option<String>>(5)?
                            .and_then(|m| serde_json::from_str::<Value>(&m).ok())
                            .and_then(|m| str_at(&m, "id").map(str::to_owned)),
                    },
                    r.get(3)?,
                ))
            })?
            .collect::<rusqlite::Result<_>>()?;
        let mut messages = self.conn.prepare(
            "SELECT id, type, time_created, data FROM session_message
             WHERE session_id = ?1 ORDER BY seq",
        )?;
        let mut parts = if self.parts_v2 {
            Some(self.conn.prepare(
                "SELECT type, data FROM session_part WHERE message_id = ?1 ORDER BY ordinal",
            )?)
        } else {
            None
        };
        for (mut head, project_id) in rows {
            head.project = self.project(head.project.take(), project_id);
            let rows: Vec<(String, String, Option<i64>, String)> = messages
                .query_map([&head.id], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
                })?
                .collect::<rusqlite::Result<_>>()?;
            let mut t = Transcript::default();
            for (id, kind, created, data) in rows {
                let Some(data) = json(&data, &format!("message {id}"), &mut self.errors) else {
                    continue;
                };
                let ts = created.and_then(DateTime::from_timestamp_millis);
                match kind.as_str() {
                    "user" => t.push(Role::User, ts, None, str_at(&data, "text").unwrap_or("")),
                    "shell" => {
                        let mut text = str_at(&data, "command").unwrap_or_default().to_owned();
                        let output = data.get("output").and_then(|o| str_at(o, "output"));
                        append(&mut text, output.unwrap_or_default());
                        t.push(Role::Shell, ts, None, &text);
                    }
                    "assistant" => {
                        let model = data.get("model").and_then(|m| str_at(m, "id"));
                        let mut items: Vec<Value> = vec![];
                        if let Some(stmt) = parts.as_mut() {
                            let rows: Vec<(String, String)> = stmt
                                .query_map([&id], |r| Ok((r.get(0)?, r.get(1)?)))?
                                .collect::<rusqlite::Result<_>>()?;
                            for (kind, data) in rows {
                                if let Some(Value::Object(mut part)) =
                                    json(&data, &format!("part of {id}"), &mut self.errors)
                                {
                                    part.insert("type".into(), Value::String(kind));
                                    items.push(Value::Object(part));
                                }
                            }
                        }
                        if let Some(Value::Array(inline)) = data.get("content") {
                            items.extend(inline.iter().cloned());
                        }
                        t.assistant(&items, ts, model);
                    }
                    _ => {} // synthetic, system, skill, compaction, switches
                }
            }
            self.seen.insert(head.id.clone());
            out.session(session(head, t, self.target));
        }
        Ok(())
    }

    fn read_v1(&mut self, out: &mut dyn Sink) -> rusqlite::Result<()> {
        let mut sessions = self.conn.prepare(
            "SELECT id, parent_id, directory, project_id, title, time_created, time_updated
             FROM session ORDER BY time_created, id",
        )?;
        let rows: Vec<(Head, Option<String>)> = sessions
            .query_map([], |r| {
                Ok((
                    Head {
                        id: r.get(0)?,
                        parent: r.get(1)?,
                        project: r.get(2)?,
                        title: r.get(4)?,
                        created: r.get(5)?,
                        updated: r.get(6)?,
                        model: None,
                    },
                    r.get(3)?,
                ))
            })?
            .collect::<rusqlite::Result<_>>()?;
        let mut messages = self.conn.prepare(
            "SELECT id, data FROM message WHERE session_id = ?1 ORDER BY time_created, id",
        )?;
        let mut parts = self
            .conn
            .prepare("SELECT data FROM part WHERE message_id = ?1 ORDER BY id")?;
        for (mut head, project_id) in rows {
            if self.seen.contains(&head.id) {
                continue;
            }
            head.project = self.project(head.project.take(), project_id);
            let rows: Vec<(String, String)> = messages
                .query_map([&head.id], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<rusqlite::Result<_>>()?;
            let mut v1 = vec![];
            for (id, data) in rows {
                let Some(message) = json(&data, &format!("message {id}"), &mut self.errors) else {
                    continue;
                };
                let rows: Vec<String> = parts
                    .query_map([&id], |r| r.get(0))?
                    .collect::<rusqlite::Result<_>>()?;
                let parts = rows
                    .iter()
                    .filter_map(|p| json(p, &format!("part of {id}"), &mut self.errors))
                    .collect();
                v1.push((message, parts));
            }
            out.session(v1_session(head, v1, self.target));
        }
        Ok(())
    }
}

/// A v1 session (database rows or legacy JSON files): messages in order, each with its parts.
pub(in crate::adapters) fn v1_session(
    head: Head,
    messages: Vec<(Value, Vec<Value>)>,
    target: &Target,
) -> Session {
    let mut t = Transcript::default();
    for (message, parts) in messages {
        let ts = message
            .get("time")
            .and_then(|t| t.get("created"))
            .and_then(Value::as_i64)
            .and_then(DateTime::from_timestamp_millis);
        match str_at(&message, "role") {
            Some("user") => {
                for part in &parts {
                    let hidden = ["synthetic", "ignored"]
                        .iter()
                        .any(|k| part.get(k).and_then(Value::as_bool) == Some(true));
                    if str_at(part, "type") == Some("text") && !hidden {
                        t.push(Role::User, ts, None, str_at(part, "text").unwrap_or(""));
                    }
                }
            }
            Some("assistant") => t.assistant(&parts, ts, str_at(&message, "modelID")),
            _ => {}
        }
    }
    session(head, t, target)
}

#[derive(Default)]
struct Transcript {
    messages: Vec<Message>,
    model_uses: Vec<String>,
}

impl Transcript {
    fn push(&mut self, role: Role, ts: Option<DateTime<Utc>>, model: Option<&str>, text: &str) {
        if text.trim().is_empty() {
            return;
        }
        self.messages.push(Message {
            idx: self.messages.len() as u32,
            role,
            ts,
            model: model.map(str::to_owned),
            text: text.to_owned(),
            lang: None,
            files: vec![],
        });
    }

    /// An assistant turn's parts, in order: text (split on code fences) and tool calls.
    fn assistant(&mut self, parts: &[Value], ts: Option<DateTime<Utc>>, model: Option<&str>) {
        if let Some(m) = model {
            self.model_uses.push(m.to_owned());
        }
        for part in parts {
            match str_at(part, "type") {
                Some("text") => {
                    for (role, lang, text) in split_fences(str_at(part, "text").unwrap_or("")) {
                        self.push(role, ts, model, &text);
                        if let Some(m) = self.messages.last_mut() {
                            m.lang = lang;
                        }
                    }
                }
                Some("tool") => {
                    let name = str_at(part, "name")
                        .or_else(|| str_at(part, "tool"))
                        .unwrap_or("tool");
                    let state = part.get("state").unwrap_or(&Value::Null);
                    let (role, text, files) = tool(name, state);
                    let before = self.messages.len();
                    self.push(role, ts, model, &text);
                    if let Some(m) = self.messages.get_mut(before) {
                        m.files = files;
                    }
                }
                _ => {} // reasoning, step markers, snapshots, patches (named by the tool too)
            }
        }
    }
}

/// One tool call: its role, its text (input then output) and the files it touched.
fn tool(name: &str, state: &Value) -> (Role, String, Vec<PathBuf>) {
    let input = state.get("input").unwrap_or(&Value::Null);
    let metadata = state.get("metadata").unwrap_or(&Value::Null);
    let output = match state.get("output") {
        Some(Value::String(s)) => s.clone(),
        _ => match state.get("content") {
            Some(Value::Array(items)) => items
                .iter()
                .filter_map(|i| str_at(i, "text"))
                .collect::<Vec<_>>()
                .join("\n"),
            _ => str_at(metadata, "output").unwrap_or_default().to_owned(),
        },
    };
    let path = ["path", "filePath"]
        .iter()
        .find_map(|k| str_at(input, k))
        .map(PathBuf::from);
    match name {
        "shell" | "bash" => {
            let mut text = str_at(input, "command").unwrap_or_default().to_owned();
            append(&mut text, &output);
            (Role::Shell, text, vec![])
        }
        "edit" | "write" | "patch" | "multiedit" | "apply_patch" => {
            let mut text = String::new();
            let mut files = vec![];
            if let Some(Value::Array(changed)) = metadata.get("files") {
                for f in changed {
                    if let Some(file) = str_at(f, "file") {
                        append(&mut text, file);
                        files.push(PathBuf::from(file));
                    }
                    append(&mut text, str_at(f, "patch").unwrap_or_default());
                }
            }
            if files.is_empty() {
                if let Some(p) = path {
                    append(&mut text, &p.to_string_lossy());
                    files.push(p);
                }
                append(&mut text, str_at(metadata, "diff").unwrap_or_default());
            }
            (Role::Diff, text, files)
        }
        _ => {
            let args: Vec<&str> = match input {
                Value::Object(map) => map.values().filter_map(Value::as_str).collect(),
                _ => vec![],
            };
            let mut text = format!("{name} {}", args.join(" ")).trim_end().to_owned();
            append(&mut text, &output);
            (Role::Tool, text, path.into_iter().collect())
        }
    }
}

fn session(head: Head, t: Transcript, target: &Target) -> Session {
    let fallback = || mtime(target.source_path);
    let started = head
        .created
        .and_then(DateTime::from_timestamp_millis)
        .unwrap_or_else(fallback);
    let updated = head
        .updated
        .and_then(DateTime::from_timestamp_millis)
        .unwrap_or(started)
        .max(started);
    let mut models = by_use(&t.model_uses);
    if models.is_empty() {
        models.extend(head.model);
    }
    let key = |id: String| SessionKey {
        harness: target.harness,
        id,
    };
    let parent = head.parent.filter(|p| !p.is_empty()).map(key);
    Session {
        key: key(head.id),
        synthetic_id: false,
        store: target.store,
        source_path: target.source_path.to_path_buf(),
        project: head.project.filter(|p| !p.is_empty()).map(PathBuf::from),
        title: head.title.filter(|t| !t.is_empty()),
        branch: None, // opencode stores no branch
        models,
        started,
        updated,
        kind: if parent.is_some() {
            SessionKind::Subagent
        } else {
            SessionKind::Main
        },
        resume_off: parent.as_ref().map(|_| SUBAGENT_RESUME_OFF.to_owned()),
        parent,
        forked_from: None,
        imported_from: None,
        messages: t.messages,
    }
}
