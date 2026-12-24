//! Devin (`dvn`): the Devin CLI SQLite store `sessions.db`, which Devin Desktop (formerly
//! Windsurf) shares through Devin Local. Experimental: Devin does not document the schema, so this
//! reads what third-party readers query (`sessions`, `message_nodes` with an OpenAI-style
//! `chat_message` JSON), validated through refinery schema 21. The retired Cascade store
//! (`~/.codeium/windsurf/cascade/*.pb`, encrypted) is not read.
//!
//! See `.scratch/aigrep/research/harness-store-windsurf.md`.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use chrono::{DateTime, Utc};
use serde_json::Value;

use super::common::{
    append, base_dir, by_use, col_or_null, columns, dedup_paths, open_db, parse_ts, str_at,
    text_of, ParseErrors, Transcript,
};
use super::{Adapter, AdapterWarning, Listing, Lost, Sink, StoreFile};
use crate::model::{
    AdapterInfo, Family, HarnessId, ResumeSpec, Role, Session, SessionKey, SessionKind, StoreDesc,
    Support,
};
use crate::Env;

pub struct Devin;

/// The newest refinery migration the readers this follows were validated against.
const SCHEMA: i64 = 21;

static INFO: AdapterInfo = AdapterInfo {
    id: HarnessId::Dvn,
    name: "Devin",
    family: Family::Editors,
    support: Support::Experimental,
    stores: &[StoreDesc {
        id: "cli",
        label: "~/.local/share/devin/cli/sessions.db",
        priority: 1,
        resume: ResumeSpec::Command {
            template: "devin -r {id}",
            from_project: true,
        },
    }],
};

/// Where `sessions.db` can be: `$DEVIN_SESSIONS_DIR` (official), `$DEVIN_DATA_DIR` (unofficial),
/// the XDG data dir (Linux, and macOS per the docs), `~/Library/Application Support` (macOS per
/// a third-party reader), `%APPDATA%` and `%LOCALAPPDATA%` (Windows).
fn store_dirs(env: &Env) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = ["DEVIN_SESSIONS_DIR", "DEVIN_DATA_DIR"]
        .iter()
        .filter_map(|v| env.var(v).map(PathBuf::from))
        .collect();
    dirs.extend([
        base_dir(env, "XDG_DATA_HOME", ".local/share").join("devin/cli"),
        env.home().join(".local/share/devin/cli"),
        env.home().join("Library/Application Support/devin/cli"),
        base_dir(env, "APPDATA", "AppData/Roaming").join("devin/cli"),
        base_dir(env, "LOCALAPPDATA", "AppData/Local").join("devin/cli"),
    ]);
    dedup_paths(dirs)
}

impl Adapter for Devin {
    fn info(&self) -> &'static AdapterInfo {
        &INFO
    }

    fn discover(&self, env: &Env, _listing: &Listing) -> Vec<StoreFile> {
        store_dirs(env)
            .into_iter()
            .map(|d| d.join("sessions.db"))
            .filter(|p| p.is_file())
            .map(|p| StoreFile::sqlite(p, "cli"))
            .collect()
    }

    fn read(&self, file: &StoreFile, _env: &Env, out: &mut dyn Sink) {
        let Some(conn) = open_db(file, out) else {
            return;
        };
        let cols = columns(&conn, "sessions");
        let node_cols = columns(&conn, "message_nodes");
        if cols.is_empty() || node_cols.is_empty() {
            return out.warning(
                AdapterWarning::UnknownSchema {
                    version: "Devin database without sessions/message_nodes tables".into(),
                },
                Lost::Unknown,
            );
        }
        let version: i64 = conn
            .query_row(
                "SELECT MAX(version) FROM refinery_schema_history",
                [],
                |r| r.get::<_, Option<i64>>(0),
            )
            .ok()
            .flatten()
            .unwrap_or(0);
        let mut errors = ParseErrors::default();
        let read = read_sessions(&conn, &cols, &node_cols, file, &mut errors, out);
        if version > SCHEMA {
            // A newer schema can keep its sessions elsewhere: finding none proves nothing.
            let lost = Lost::unless(read.as_ref().is_ok_and(|n| *n > 0));
            out.warning(
                AdapterWarning::UnknownSchema {
                    version: format!("Devin schema {version}"),
                },
                lost,
            );
        }
        if let Err(e) = read {
            out.warning(
                AdapterWarning::UnknownSchema {
                    version: format!("Devin schema {version}: {e}"),
                },
                Lost::Unknown,
            );
        }
        // A message that isn't JSON is left out of its session, never the session.
        errors.report(Lost::Nothing, out);
    }
}

struct Head {
    id: String,
    project: Option<String>,
    workspaces: Option<String>,
    model: Option<String>,
    created: Option<i64>,
    updated: Option<i64>,
    title: Option<String>,
    main_chain: Option<i64>,
    hidden: bool,
}

struct Node {
    id: i64,
    parent: Option<i64>,
    message: String,
    created: Option<i64>,
}

/// Gives every session; returns how many the database holds, hidden ones included.
fn read_sessions(
    conn: &rusqlite::Connection,
    cols: &[String],
    node_cols: &[String],
    file: &StoreFile,
    errors: &mut ParseErrors,
    out: &mut dyn Sink,
) -> rusqlite::Result<usize> {
    let c = |n| col_or_null(cols, n);
    let sql = format!(
        "SELECT id, {}, {}, {}, {}, {}, {}, {}, {} FROM sessions ORDER BY created_at, id",
        c("working_directory"),
        c("workspace_dirs"),
        c("model"),
        c("created_at"),
        c("last_activity_at"),
        c("title"),
        c("main_chain_id"),
        c("hidden"),
    );
    let heads: Vec<Head> = conn
        .prepare(&sql)?
        .query_map([], |r| {
            Ok(Head {
                id: r.get(0)?,
                project: r.get(1)?,
                workspaces: r.get(2)?,
                model: r.get(3)?,
                created: r.get(4)?,
                updated: r.get(5)?,
                title: r.get(6)?,
                main_chain: r.get(7)?,
                hidden: r.get::<_, Option<i64>>(8)?.unwrap_or(0) != 0,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    let mut nodes = conn.prepare(&format!(
        "SELECT node_id, {}, chat_message, created_at FROM message_nodes
         WHERE session_id = ?1 ORDER BY created_at, node_id",
        col_or_null(node_cols, "parent_node_id"),
    ))?;
    let found = heads.len();
    for head in heads {
        if head.hidden {
            continue;
        }
        let rows: Vec<Node> = nodes
            .query_map([&head.id], |r| {
                Ok(Node {
                    id: r.get(0)?,
                    parent: r.get(1)?,
                    message: r.get(2)?,
                    created: r.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        let mut t = Transcript::default();
        let mut calls: HashMap<String, usize> = HashMap::new();
        let mut last: Option<DateTime<Utc>> = None;
        for node in main_chain(rows, head.main_chain) {
            let message: Value = match serde_json::from_str(&node.message) {
                Ok(v) => v,
                Err(e) => {
                    errors.add(|| format!("{} node {}: {e}", head.id, node.id));
                    continue;
                }
            };
            let meta = message.get("metadata");
            let ts = meta
                .and_then(|m| str_at(m, "created_at"))
                .and_then(parse_ts)
                .or_else(|| node.created.and_then(|s| DateTime::from_timestamp(s, 0)));
            last = last.max(ts);
            let model = meta.and_then(|m| str_at(m, "generation_model"));
            let content = message.get("content").map(text_of).unwrap_or_default();
            match str_at(&message, "role") {
                Some("user") => {
                    t.push(Role::User, ts, None, &content, vec![]);
                }
                Some("assistant") => {
                    if let Some(m) = model {
                        t.model_uses.push(m.to_owned());
                    }
                    t.prose(ts, model, &content);
                    let empty = vec![];
                    let tool_calls = message.get("tool_calls").and_then(Value::as_array);
                    for call in tool_calls.unwrap_or(&empty) {
                        let (role, text, files) = tool(call);
                        if let Some(i) = t.push(role, ts, model, &text, files) {
                            if let Some(id) = str_at(call, "id") {
                                calls.insert(id.to_owned(), i);
                            }
                        }
                    }
                }
                Some("tool") => {
                    let id = str_at(&message, "tool_call_id").unwrap_or_default();
                    if let Some(&i) = calls.get(id) {
                        t.append_to(i, &content);
                    }
                }
                _ => {} // system prompts and notifications
            }
        }
        out.session(session(head, t, last, file));
    }
    Ok(found)
}

/// The nodes of the session's current branch, root first: from `main_chain_id` back through
/// `parent_node_id`. Without a recorded chain, every node in time order.
fn main_chain(nodes: Vec<Node>, tip: Option<i64>) -> Vec<Node> {
    let Some(tip) = tip else {
        return nodes;
    };
    let parents: HashMap<i64, Option<i64>> = nodes.iter().map(|n| (n.id, n.parent)).collect();
    if !parents.contains_key(&tip) {
        return nodes;
    }
    let mut chain = vec![];
    let mut seen = HashSet::new();
    let mut at = Some(tip);
    while let Some(id) = at.filter(|id| seen.insert(*id)) {
        chain.push(id);
        at = parents.get(&id).copied().flatten();
    }
    chain.reverse();
    let mut by_id: HashMap<i64, Node> = nodes.into_iter().map(|n| (n.id, n)).collect();
    chain
        .into_iter()
        .filter_map(|id| by_id.remove(&id))
        .collect()
}

/// One tool call (`{name, arguments}` or OpenAI's `{function: {name, arguments}}`, the arguments
/// an object or a JSON string): its role, its text and the files it touched. Devin's tool names
/// are undocumented, so roles are guessed from the name.
fn tool(call: &Value) -> (Role, String, Vec<PathBuf>) {
    let function = call.get("function");
    let name = str_at(call, "name")
        .or_else(|| function.and_then(|f| str_at(f, "name")))
        .unwrap_or("tool");
    let args = call
        .get("arguments")
        .or_else(|| function.and_then(|f| f.get("arguments")))
        .cloned()
        .unwrap_or(Value::Null);
    let args = match args {
        Value::String(s) => serde_json::from_str(&s).unwrap_or(Value::String(s)),
        other => other,
    };
    let arg = |k: &str| str_at(&args, k).unwrap_or_default();
    let path = ["file_path", "path", "filePath"]
        .iter()
        .find_map(|k| str_at(&args, k))
        .map(str::to_owned);
    let lower = name.to_ascii_lowercase();
    let is = |words: &[&str]| words.iter().any(|w| lower.contains(w));
    if is(&["exec", "shell", "bash", "command", "terminal"]) {
        return (Role::Shell, arg("command").to_owned(), vec![]);
    }
    if is(&["edit", "write", "patch", "replace"]) {
        let mut text = path.clone().unwrap_or_default();
        for l in arg("old_string").lines() {
            append(&mut text, &format!("-{l}"));
        }
        for l in arg("new_string").lines() {
            append(&mut text, &format!("+{l}"));
        }
        append(&mut text, arg("content"));
        return (
            Role::Diff,
            text,
            path.map(PathBuf::from).into_iter().collect(),
        );
    }
    let values: Vec<&str> = match &args {
        Value::Object(map) => map.values().filter_map(Value::as_str).collect(),
        Value::String(s) => vec![s.as_str()],
        _ => vec![],
    };
    let text = format!("{name} {}", values.join(" ")).trim_end().to_owned();
    (
        Role::Tool,
        text,
        path.map(PathBuf::from).into_iter().collect(),
    )
}

/// `workspace_dirs`: a JSON array, a bare path, or one path per line.
fn first_workspace(dirs: &str) -> Option<String> {
    match serde_json::from_str::<Value>(dirs) {
        Ok(Value::Array(items)) => items.iter().find_map(Value::as_str).map(str::to_owned),
        Ok(Value::String(s)) => Some(s),
        _ => dirs.lines().next().map(str::to_owned),
    }
    .filter(|d| !d.trim().is_empty())
}

fn session(head: Head, t: Transcript, last: Option<DateTime<Utc>>, file: &StoreFile) -> Session {
    let at = |s: Option<i64>| s.and_then(|s| DateTime::from_timestamp(s, 0));
    let started = at(head.created)
        .or(t.messages.first().and_then(|m| m.ts))
        .unwrap_or_else(|| super::common::mtime(&file.path));
    let updated = at(head.updated).max(last).unwrap_or(started).max(started);
    let project = head
        .project
        .filter(|p| !p.is_empty())
        .or_else(|| head.workspaces.as_deref().and_then(first_workspace));
    let mut models = by_use(&t.model_uses);
    if models.is_empty() {
        models.extend(head.model.filter(|m| !m.is_empty()));
    }
    Session {
        key: SessionKey {
            harness: HarnessId::Dvn,
            id: head.id,
        },
        synthetic_id: false,
        store: file.store,
        source_path: file.path.clone(),
        project: project.map(PathBuf::from),
        title: head.title.filter(|t| !t.is_empty()),
        branch: None, // not recorded, as far as known
        models,
        started,
        updated,
        kind: SessionKind::Main,
        parent: None,
        forked_from: None,
        imported_from: None,
        resume_off: None,
        messages: t.messages,
    }
}
