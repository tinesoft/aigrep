//! Copilot VS Code (`cpv`): VS Code's own chat store, one file per session, in every VS Code user
//! data dir (Stable, Insiders, portable):
//! - `workspaceStorage/<id>/chatSessions/<session>.jsonl`, a mutation log replayed in order
//!   (VS Code ≥ 1.109), or `<session>.json`, the same object already replayed (older releases);
//!   the folder is in the sibling `workspace.json`;
//! - `globalStorage/{emptyWindowChatSessions,transferredChatSessions}/` the same files, for
//!   windows without a folder and sessions moved between workspaces.
//!
//! Titles VS Code generated live in the session index (`chat.ChatSessionStore.index` in the
//! `state.vscdb` next to `chatSessions/`), read through a snapshot copy.
//!
//! See `.scratch/aigrep/research/harness-store-copilot-vscode.md`.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use chrono::{DateTime, TimeZone, Utc};
use serde_json::Value;

use super::common::ParseErrors;
use super::common::{append, by_use, mtime, split_fences, str_at};
use super::formats::vscode::{item, uri_path, user_dirs, workspace_folder, DbCache};
use super::{Adapter, AdapterWarning, Listing, Lost, Sink, StoreFile};
use crate::model::{
    AdapterInfo, Family, HarnessId, Message, ResumeSpec, Role, Session, SessionKey, SessionKind,
    StoreDesc, Support,
};
use crate::Env;

pub struct CopilotVsCode;

const RESUME: ResumeSpec = ResumeSpec::Unavailable {
    reason: "no resume by id · open the project in VS Code, then its chat history",
};

static INFO: AdapterInfo = AdapterInfo {
    id: HarnessId::Cpv,
    name: "Copilot VS Code",
    family: Family::GitHub,
    support: Support::Partial,
    stores: &[
        StoreDesc {
            id: "workspace",
            label: "<VS Code user dir>/workspaceStorage/*/chatSessions",
            priority: 2,
            resume: RESUME,
        },
        StoreDesc {
            id: "global",
            label: "<VS Code user dir>/globalStorage/{emptyWindow,transferred}ChatSessions",
            priority: 1,
            resume: RESUME,
        },
    ],
};

const PRODUCTS: &[&str] = &["Code", "Code - Insiders"];
const GLOBAL_DIRS: &[&str] = &["emptyWindowChatSessions", "transferredChatSessions"];
/// Session object versions VS Code reads (`ISerializableChatDataIn`).
const VERSIONS: std::ops::RangeInclusive<u64> = 1..=3;
const INDEX_KEY: &str = "chat.ChatSessionStore.index";

/// Session id → title, per `state.vscdb`.
static TITLES: DbCache<HashMap<String, String>> = DbCache::new();

fn user_data_dirs(env: &Env) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = env
        .var("VSCODE_PORTABLE")
        .map(|p| Path::new(p).join("user-data/User"))
        .filter(|p| p.is_dir())
        .into_iter()
        .collect();
    for dir in user_dirs(env, PRODUCTS) {
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    dirs
}

/// Session files in a `chatSessions`-style dir. A `.json` with a `.jsonl` twin is the older
/// copy VS Code no longer reads, so it is passed over.
fn session_files(listing: &Listing, dir: &Path, store: &'static str) -> Vec<StoreFile> {
    let files = listing.entries(dir);
    files
        .iter()
        .filter(|p| p.is_file())
        .filter(|p| match p.extension().and_then(|e| e.to_str()) {
            Some("jsonl") => true,
            Some("json") => {
                let newer = p.with_extension("jsonl");
                let replaced = files.contains(&newer);
                if replaced {
                    listing.pass_over(p.to_path_buf(), Some(&newer));
                }
                !replaced
            }
            _ => false,
        })
        .map(|p| StoreFile::file(p.clone(), store))
        .collect()
}

impl Adapter for CopilotVsCode {
    fn info(&self) -> &'static AdapterInfo {
        &INFO
    }

    fn discover(&self, env: &Env, listing: &Listing) -> Vec<StoreFile> {
        let mut out = vec![];
        for user in user_data_dirs(env) {
            for ws in listing.dirs(&user.join("workspaceStorage")) {
                out.extend(session_files(
                    listing,
                    &ws.join("chatSessions"),
                    "workspace",
                ));
            }
            for dir in GLOBAL_DIRS {
                out.extend(session_files(
                    listing,
                    &user.join("globalStorage").join(dir),
                    "global",
                ));
            }
        }
        out
    }

    fn read(&self, file: &StoreFile, env: &Env, out: &mut dyn Sink) {
        let text = match fs::read_to_string(&file.path) {
            Ok(text) => text,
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
        let mut errors = ParseErrors::default();
        let name = file_name(&file.path);
        let data = if file.path.extension().is_some_and(|e| e == "jsonl") {
            replay(&text, &name, &mut errors, out)
        } else {
            match serde_json::from_str::<Value>(&text) {
                Ok(v) => Some(v),
                Err(e) => {
                    errors.add(|| format!("{name}: {e}"));
                    None
                }
            }
        };
        let Some(data) = data else {
            return errors.report(Lost::Unknown, out);
        };
        let version = data.get("version").and_then(Value::as_u64).unwrap_or(1);
        if !VERSIONS.contains(&version) {
            errors.report(Lost::Unknown, out);
            return out.warning(
                AdapterWarning::UnknownSchema {
                    version: format!("chat session version {version}"),
                },
                Lost::Unknown,
            );
        }
        // `chatSessions/` (or `emptyWindowChatSessions/`) sits in the workspace (or global)
        // storage dir, next to its `state.vscdb` and `workspace.json`.
        let storage = file.path.parent().and_then(Path::parent);
        let mut index_title = |id: &str| {
            let db = storage?.join("state.vscdb");
            let titles = TITLES.get(&db, env, out, load_titles)?;
            titles.get(id).cloned()
        };
        let stem = file.path.file_stem().unwrap_or_default().to_string_lossy();
        let id = str_at(&data, "sessionId").unwrap_or(&stem).to_owned();
        let title = ["customTitle", "computedTitle"]
            .iter()
            .find_map(|k| str_at(&data, k).filter(|t| !t.trim().is_empty()))
            .map(str::to_owned)
            .or_else(|| index_title(&id));
        let project = data
            .get("workingDirectory")
            .and_then(uri_path)
            .or_else(|| storage.and_then(workspace_folder));
        let session = to_session(&data, id, file, project, title);
        let named = str_at(&data, "sessionId").is_some();
        errors.report(Lost::unless(named && session.is_some()), out);
        if let Some(session) = session {
            out.session(session);
        }
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn load_titles(conn: &rusqlite::Connection) -> rusqlite::Result<HashMap<String, String>> {
    let index = item(conn, INDEX_KEY)?;
    let entries = index.as_ref().and_then(|i| i.get("entries"));
    let titles = entries
        .and_then(Value::as_object)
        .map(|entries| {
            entries
                .iter()
                .filter_map(|(id, e)| Some((id.clone(), str_at(e, "title")?.to_owned())))
                .collect()
        })
        .unwrap_or_default();
    Ok(titles)
}

/// Replays a `.jsonl` mutation log: `{kind:0,v}` the initial state, then `{kind:1,k,v}` set,
/// `{kind:2,k,v,i?}` push (after truncating to `i`), `{kind:3,k}` delete. An unparsable last
/// line is a write in progress and is ignored.
fn replay(text: &str, name: &str, errors: &mut ParseErrors, out: &mut dyn Sink) -> Option<Value> {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let mut root: Option<Value> = None;
    let mut unknown: Option<u64> = None;
    for (n, line) in lines.iter().enumerate() {
        let entry: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(_) if n + 1 == lines.len() => break,
            Err(e) => {
                errors.add(|| format!("{name}:{}: {e}", n + 1));
                continue;
            }
        };
        let kind = entry.get("kind").and_then(Value::as_u64);
        let path: &[Value] = entry
            .get("k")
            .and_then(Value::as_array)
            .map_or(&[], Vec::as_slice);
        let value = entry.get("v").cloned().unwrap_or(Value::Null);
        match (kind, root.as_mut()) {
            (Some(0), _) => root = Some(value),
            (Some(1..=3), None) => {
                errors.add(|| format!("{name}:{}: change before the initial state", n + 1));
            }
            (Some(1), Some(root)) => set(root, path, value),
            (Some(2), Some(root)) => {
                let truncate = entry.get("i").and_then(Value::as_u64);
                push(root, path, value, truncate);
            }
            (Some(3), Some(root)) => delete(root, path),
            (other, _) => unknown = unknown.or(Some(other.unwrap_or(u64::MAX))),
        }
    }
    if let Some(kind) = unknown {
        out.warning(
            AdapterWarning::UnknownSchema {
                version: format!("chat mutation kind {kind}"),
            },
            Lost::unless(root.is_some()),
        );
    }
    root
}

fn child<'a>(v: &'a mut Value, key: &Value) -> Option<&'a mut Value> {
    match (v, key) {
        (Value::Object(map), Value::String(k)) => map.get_mut(k),
        (Value::Array(items), Value::Number(i)) => items.get_mut(i.as_u64()? as usize),
        _ => None,
    }
}

fn walk<'a>(root: &'a mut Value, path: &[Value]) -> Option<&'a mut Value> {
    path.iter().try_fold(root, |v, k| child(v, k))
}

fn set(root: &mut Value, path: &[Value], value: Value) {
    let Some((last, parent)) = path.split_last() else {
        *root = value;
        return;
    };
    match (walk(root, parent), last) {
        (Some(Value::Object(map)), Value::String(k)) => {
            map.insert(k.clone(), value);
        }
        (Some(Value::Array(items)), Value::Number(i)) => {
            let i = i.as_u64().unwrap_or(u64::MAX) as usize;
            if i < items.len() {
                items[i] = value;
            } else if i == items.len() {
                items.push(value);
            }
        }
        _ => {}
    }
}

fn push(root: &mut Value, path: &[Value], value: Value, truncate: Option<u64>) {
    let target = match walk(root, path) {
        Some(Value::Null) | None => {
            set(root, path, Value::Array(vec![]));
            walk(root, path)
        }
        found => found,
    };
    if let Some(Value::Array(items)) = target {
        if let Some(i) = truncate {
            items.truncate(i as usize);
        }
        match value {
            Value::Array(more) => items.extend(more),
            one => items.push(one),
        }
    }
}

fn delete(root: &mut Value, path: &[Value]) {
    let Some((last, parent)) = path.split_last() else {
        return;
    };
    match (walk(root, parent), last) {
        (Some(Value::Object(map)), Value::String(k)) => {
            map.remove(k);
        }
        (Some(Value::Array(items)), Value::Number(i)) => {
            let i = i.as_u64().unwrap_or(u64::MAX) as usize;
            if i < items.len() {
                items.remove(i);
            }
        }
        _ => {}
    }
}

fn ms(v: Option<&Value>) -> Option<DateTime<Utc>> {
    Utc.timestamp_millis_opt(v?.as_i64()?).single()
}

/// Text of a markdown-ish value: a string or `{value: string}`.
fn md(v: Option<&Value>) -> Option<&str> {
    let v = v?;
    v.as_str().or_else(|| str_at(v, "value"))
}

struct Builder {
    messages: Vec<Message>,
    ts: Option<DateTime<Utc>>,
    model: Option<String>,
}

impl Builder {
    fn push(&mut self, role: Role, text: String, lang: Option<String>, files: Vec<PathBuf>) {
        if text.trim().is_empty() {
            return;
        }
        self.messages.push(Message {
            idx: self.messages.len() as u32,
            role,
            ts: self.ts,
            model: (role != Role::User).then(|| self.model.clone()).flatten(),
            text,
            lang,
            files,
        });
    }

    fn prose(&mut self, text: &mut String) {
        for (role, lang, body) in split_fences(text) {
            self.push(role, body, lang, vec![]);
        }
        text.clear();
    }

    fn request(&mut self, req: &Value) {
        self.ts = ms(req.get("timestamp"));
        self.model = str_at(req, "modelId").map(str::to_owned);
        let message = req.get("message");
        let user = message
            .and_then(Value::as_str)
            .or_else(|| message.and_then(|m| str_at(m, "text")))
            .unwrap_or_default();
        self.push(Role::User, user.trim().to_owned(), None, vec![]);
        let mut prose = String::new();
        let parts = req.get("response").and_then(Value::as_array);
        for part in parts.into_iter().flatten() {
            match str_at(part, "kind") {
                None | Some("markdownContent") => {
                    if let Some(text) = md(part.get("content")).or_else(|| md(Some(part))) {
                        prose.push_str(text);
                    }
                }
                Some("inlineReference") => {
                    let r = part.get("inlineReference");
                    let name = str_at(part, "name").map(str::to_owned).or_else(|| {
                        let path = uri_path(r?)?;
                        Some(path.file_name()?.to_string_lossy().into_owned())
                    });
                    prose.push_str(&name.unwrap_or_default());
                }
                Some("thinking") => {
                    self.prose(&mut prose);
                    let text = match part.get("value") {
                        Some(Value::Array(chunks)) => {
                            chunks.iter().filter_map(Value::as_str).collect()
                        }
                        other => md(other).unwrap_or_default().to_owned(),
                    };
                    self.push(Role::Agent, text.trim().to_owned(), None, vec![]);
                }
                Some("toolInvocationSerialized") => {
                    self.prose(&mut prose);
                    self.tool(part);
                }
                Some("textEditGroup") => {
                    self.prose(&mut prose);
                    let path = part.get("uri").and_then(uri_path);
                    let mut text = path
                        .as_ref()
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let edits = part.get("edits").and_then(Value::as_array);
                    for edit in edits
                        .into_iter()
                        .flatten()
                        .flat_map(|e| e.as_array())
                        .flatten()
                    {
                        append(&mut text, str_at(edit, "text").unwrap_or_default());
                    }
                    self.push(Role::Diff, text, None, path.into_iter().collect());
                }
                // Progress, confirmations, warnings, code block links, undo stops, …
                Some(_) => {}
            }
        }
        self.prose(&mut prose);
    }

    fn tool(&mut self, part: &Value) {
        let data = part.get("toolSpecificData");
        if data.and_then(|d| str_at(d, "kind")) == Some("terminal") {
            let data = data.unwrap_or(&Value::Null);
            let cmd = data.get("commandLine");
            let cmd = ["userEdited", "toolEdited", "original"]
                .iter()
                .find_map(|k| cmd.and_then(|c| str_at(c, k)))
                .unwrap_or_default();
            let mut text = cmd.to_owned();
            let output = data.get("terminalCommandOutput");
            append(
                &mut text,
                output.and_then(|o| str_at(o, "text")).unwrap_or(""),
            );
            return self.push(Role::Shell, text, None, vec![]);
        }
        let mut text = str_at(part, "toolId").unwrap_or("tool").to_owned();
        let said = md(part.get("invocationMessage")).or_else(|| md(part.get("pastTenseMessage")));
        if let Some(said) = said {
            text.push(' ');
            text.push_str(said);
        }
        self.push(Role::Tool, text, None, vec![]);
    }
}

fn to_session(
    data: &Value,
    id: String,
    file: &StoreFile,
    project: Option<PathBuf>,
    title: Option<String>,
) -> Option<Session> {
    let requests = data.get("requests").and_then(Value::as_array)?;
    let mut b = Builder {
        messages: vec![],
        ts: None,
        model: None,
    };
    let mut models = vec![];
    let mut last: Option<DateTime<Utc>> = None;
    for req in requests {
        b.request(req);
        models.extend(b.model.clone());
        let end = req
            .get("timestamp")
            .and_then(Value::as_i64)
            .map(|t| t + req.get("elapsedMs").and_then(Value::as_i64).unwrap_or(0));
        last = last.max(ms(end.map(Value::from).as_ref()));
    }
    if b.messages.is_empty() {
        return None;
    }
    let started = ms(data.get("creationDate"))
        .or(b.messages.iter().find_map(|m| m.ts))
        .unwrap_or_else(|| mtime(&file.path));
    Some(Session {
        key: SessionKey {
            harness: HarnessId::Cpv,
            id,
        },
        synthetic_id: false,
        store: file.store,
        source_path: file.path.clone(),
        project,
        title,
        branch: data
            .get("repoData")
            .and_then(|r| str_at(r, "localBranch"))
            .map(str::to_owned),
        models: by_use(&models),
        started,
        updated: last.unwrap_or(started).max(started),
        kind: SessionKind::Main,
        parent: None,
        forked_from: None,
        imported_from: None,
        resume_off: None,
        messages: b.messages,
    })
}
