//! Zed (`zed`): the native agent's SQLite store `<Zed data dir>/threads/threads.db`, one row per
//! thread, the transcript a zstd-compressed (or, in old rows, plain) JSON blob. Zed adds columns
//! over time, so optional ones are read only when present. Messages carry no timestamps.
//!
//! See `.scratch/aigrep/research/harness-store-zed.md`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use chrono::{DateTime, Utc};
use serde_json::Value;

use super::common::{
    append, base_dir, by_use, col_or_null, columns, dedup_paths, mtime, open_db, parse_ts, str_at,
    text_of, ParseErrors, Transcript,
};
use super::{Adapter, AdapterWarning, Listing, Lost, Sink, StoreFile};
use crate::model::{
    AdapterInfo, Family, HarnessId, ResumeSpec, Role, Session, SessionKey, SessionKind, StoreDesc,
    Support,
};
use crate::Env;

pub struct Zed;

/// The thread format version this adapter reads (`DbThread`'s `"version"`).
const VERSION: &str = "0.3.0";

static INFO: AdapterInfo = AdapterInfo {
    id: HarnessId::Zed,
    name: "Zed",
    family: Family::Editors,
    support: Support::Partial,
    stores: &[StoreDesc {
        id: "threads",
        label: "<Zed data dir>/threads/threads.db",
        priority: 1,
        resume: ResumeSpec::Unavailable {
            reason: "no resume by id · Zed reopens the project only",
        },
    }],
};

/// Zed's data dir on each OS (`paths::data_dir()`), probed everywhere so tests cover them all:
/// Linux `$XDG_DATA_HOME|~/.local/share/zed`, Flatpak, macOS `~/Library/Application Support/Zed`,
/// Windows `%LOCALAPPDATA%\Zed`.
fn data_dirs(env: &Env) -> Vec<PathBuf> {
    dedup_paths(vec![
        base_dir(env, "XDG_DATA_HOME", ".local/share").join("zed"),
        base_dir(env, "FLATPAK_XDG_DATA_HOME", ".var/app/dev.zed.Zed/data").join("zed"),
        env.home().join("Library/Application Support/Zed"),
        base_dir(env, "LOCALAPPDATA", "AppData/Local").join("Zed"),
    ])
}

impl Adapter for Zed {
    fn info(&self) -> &'static AdapterInfo {
        &INFO
    }

    fn discover(&self, env: &Env, _listing: &Listing) -> Vec<StoreFile> {
        data_dirs(env)
            .into_iter()
            .map(|d| d.join("threads/threads.db"))
            .filter(|p| p.is_file())
            .map(|p| StoreFile::sqlite(p, "threads"))
            .collect()
    }

    fn read(&self, file: &StoreFile, _env: &Env, out: &mut dyn Sink) {
        let Some(conn) = open_db(file, out) else {
            return;
        };
        let cols = columns(&conn, "threads");
        if cols.is_empty() {
            return out.warning(
                AdapterWarning::UnknownSchema {
                    version: "Zed database without a threads table".into(),
                },
                Lost::Unknown,
            );
        }
        let sql = format!(
            "SELECT id, summary, updated_at, data_type, data, {}, {}, {}, {} FROM threads ORDER BY id",
            col_or_null(&cols, "parent_id"),
            col_or_null(&cols, "folder_paths"),
            col_or_null(&cols, "folder_paths_order"),
            col_or_null(&cols, "created_at"),
        );
        // Collect the rows first and decode afterwards, outside the read.
        let rows: rusqlite::Result<Vec<Row>> = conn.prepare(&sql).and_then(|mut s| {
            s.query_map([], |r| {
                Ok(Row {
                    id: r.get(0)?,
                    summary: r.get(1)?,
                    updated_at: r.get(2)?,
                    data_type: r.get(3)?,
                    data: r.get(4)?,
                    parent_id: r.get(5)?,
                    folder_paths: r.get(6)?,
                    folder_paths_order: r.get(7)?,
                    created_at: r.get(8)?,
                })
            })?
            .collect()
        });
        let rows = match rows {
            Ok(rows) => rows,
            Err(e) => {
                return out.warning(
                    AdapterWarning::UnknownSchema {
                        version: format!("Zed threads table: {e}"),
                    },
                    Lost::Unknown,
                )
            }
        };
        drop(conn);
        let mut errors = ParseErrors::default();
        let mut corrupt = BTreeSet::new();
        // Unknown versions, and the threads of each.
        let mut versions: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for row in rows {
            let thread = match decode(&row) {
                Ok(t) => t,
                Err(e) => {
                    errors.add(|| format!("thread {}: {e}", row.id));
                    corrupt.insert(row.id);
                    continue;
                }
            };
            match str_at(&thread, "version") {
                Some(VERSION) => out.session(session(row, &thread, file)),
                other => {
                    let version = other.unwrap_or("none").to_owned();
                    versions.entry(version).or_default().insert(row.id);
                }
            }
        }
        for (v, ids) in versions {
            out.warning(
                AdapterWarning::UnknownSchema {
                    version: format!("Zed thread version {v}"),
                },
                Lost::Sessions(ids),
            );
        }
        errors.report(Lost::Sessions(corrupt), out);
    }
}

struct Row {
    id: String,
    summary: Option<String>,
    updated_at: Option<String>,
    data_type: Option<String>,
    data: Option<Vec<u8>>,
    parent_id: Option<String>,
    folder_paths: Option<String>,
    folder_paths_order: Option<String>,
    created_at: Option<String>,
}

fn decode(row: &Row) -> Result<Value, String> {
    let data = row.data.as_deref().unwrap_or_default();
    let json = match row.data_type.as_deref() {
        Some("zstd") => zstd::decode_all(data).map_err(|e| format!("zstd: {e}"))?,
        Some("json") => data.to_vec(),
        other => return Err(format!("unknown data_type {other:?}")),
    };
    serde_json::from_slice(&json).map_err(|e| e.to_string())
}

/// The first folder in the user's order (`folder_paths` is sorted, `folder_paths_order` holds
/// each path's original position).
fn first_folder(paths: &str, order: Option<&str>) -> Option<String> {
    let paths: Vec<&str> = paths.split('\n').filter(|p| !p.is_empty()).collect();
    let order: Vec<usize> = order
        .unwrap_or_default()
        .split(',')
        .filter_map(|i| i.trim().parse().ok())
        .collect();
    if order.len() == paths.len() {
        if let Some(pos) = order.iter().position(|&o| o == 0) {
            return Some(paths[pos].to_owned());
        }
    }
    paths.first().map(|p| (*p).to_owned())
}

fn session(row: Row, thread: &Value, file: &StoreFile) -> Session {
    let snapshot = thread
        .get("initial_project_snapshot")
        .and_then(|s| s.get("worktree_snapshots"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let project = row
        .folder_paths
        .as_deref()
        .and_then(|p| first_folder(p, row.folder_paths_order.as_deref()))
        .or_else(|| {
            snapshot
                .iter()
                .find_map(|w| str_at(w, "worktree_path").map(str::to_owned))
        })
        .filter(|p| !p.is_empty());
    let branch = snapshot.iter().find_map(|w| {
        w.get("git_state")
            .and_then(|g| str_at(g, "current_branch"))
            .map(str::to_owned)
    });
    let model = thread.get("model").and_then(|m| str_at(m, "model"));
    let parent = row
        .parent_id
        .clone()
        .or_else(|| {
            thread
                .get("subagent_context")
                .and_then(|c| str_at(c, "parent_thread_id"))
                .map(str::to_owned)
        })
        .filter(|p| !p.is_empty())
        .map(|id| SessionKey {
            harness: HarnessId::Zed,
            id,
        });
    let ts = |s: Option<&str>| s.and_then(parse_ts);
    let updated = ts(row.updated_at.as_deref())
        .or_else(|| ts(str_at(thread, "updated_at")))
        .unwrap_or_else(|| mtime(&file.path));
    let started: DateTime<Utc> = ts(row.created_at.as_deref())
        .unwrap_or(updated)
        .min(updated);
    let mut t = transcript(thread, model);
    let mut models = by_use(&std::mem::take(&mut t.model_uses));
    if models.is_empty() {
        models.extend(model.map(str::to_owned));
    }
    let title = row
        .summary
        .or_else(|| str_at(thread, "title").map(str::to_owned))
        .filter(|t| !t.is_empty());
    Session {
        key: SessionKey {
            harness: HarnessId::Zed,
            id: row.id,
        },
        synthetic_id: false,
        store: file.store,
        source_path: file.path.clone(),
        project: project.map(PathBuf::from),
        title,
        branch,
        models,
        started,
        updated,
        kind: if parent.is_some() {
            SessionKind::Subagent
        } else {
            SessionKind::Main
        },
        parent,
        forked_from: None,
        imported_from: None,
        // The store has no resume at all; its reason covers every thread.
        resume_off: None,
        messages: t.messages,
    }
}

/// Messages in order. Zed records no per-message time, so `ts` stays `None`.
fn transcript(thread: &Value, model: Option<&str>) -> Transcript {
    let mut t = Transcript::default();
    let empty = vec![];
    let messages = thread
        .get("messages")
        .and_then(Value::as_array)
        .unwrap_or(&empty);
    for message in messages {
        if let Some(user) = message.get("User") {
            let mut text = String::new();
            for part in content(user) {
                if let Some(s) = part.get("Text").and_then(Value::as_str) {
                    append(&mut text, s);
                } else if let Some(m) = part.get("Mention") {
                    // The attached file or symbol body: context, kept with the prompt.
                    append(&mut text, str_at(m, "content").unwrap_or_default());
                }
            }
            t.push(Role::User, None, None, &text, vec![]);
        } else if let Some(agent) = message.get("Agent") {
            if let Some(m) = model {
                t.model_uses.push(m.to_owned());
            }
            let results = agent.get("tool_results");
            for part in content(agent) {
                if let Some(s) = part.get("Text").and_then(Value::as_str) {
                    t.prose(None, model, s);
                } else if let Some(tool) = part.get("ToolUse") {
                    let id = str_at(tool, "id").unwrap_or_default();
                    let output = results
                        .and_then(|r| r.get(id))
                        .and_then(|r| r.get("content"))
                        .map(text_of)
                        .unwrap_or_default();
                    let (role, mut text, files) = tool_use(tool);
                    append(&mut text, &output);
                    t.push(role, None, model, &text, files);
                }
                // Thinking, RedactedThinking: not indexed.
            }
        }
        // "Resume" markers and compaction summaries repeat earlier turns.
    }
    t
}

fn content(v: &Value) -> &[Value] {
    v.get("content")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
}

/// A tool use's input: the JSON value, or its `{"type":"json","value":…}` wrapper, or else the
/// `raw_input` text.
fn input(tool: &Value) -> Value {
    match tool.get("input") {
        Some(Value::Object(map)) if map.get("type").and_then(Value::as_str) == Some("json") => {
            map.get("value").cloned().unwrap_or(Value::Null)
        }
        Some(v @ Value::Object(_)) => v.clone(),
        _ => str_at(tool, "raw_input")
            .and_then(|r| serde_json::from_str(r).ok())
            .unwrap_or(Value::Null),
    }
}

/// One tool use: its role, input text and the files it touched (output appended by the caller).
fn tool_use(tool: &Value) -> (Role, String, Vec<PathBuf>) {
    let name = str_at(tool, "name").unwrap_or("tool");
    let input = input(tool);
    let path = str_at(&input, "path").map(str::to_owned);
    match name {
        "terminal" | "sandboxed_terminal" => (
            Role::Shell,
            str_at(&input, "command").unwrap_or_default().to_owned(),
            vec![],
        ),
        "edit_file" | "write_file" => {
            let mut text = path.clone().unwrap_or_default();
            append(
                &mut text,
                str_at(&input, "display_description").unwrap_or_default(),
            );
            (
                Role::Diff,
                text,
                path.into_iter().map(PathBuf::from).collect(),
            )
        }
        _ => {
            let args: Vec<&str> = match &input {
                Value::Object(map) => map.values().filter_map(Value::as_str).collect(),
                _ => vec![],
            };
            let text = format!("{name} {}", args.join(" ")).trim_end().to_owned();
            let touches = [
                "read_file",
                "delete_path",
                "move_path",
                "copy_path",
                "create_directory",
            ];
            let files = path
                .filter(|_| touches.contains(&name))
                .map(PathBuf::from)
                .into_iter()
                .collect();
            (Role::Tool, text, files)
        }
    }
}
