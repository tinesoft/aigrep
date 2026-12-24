//! Kiro (`kir`): the IDE and the CLI, across four store generations read by one adapter.
//!
//! - `v3`: `$KIRO_HOME|~/.kiro/sessions/<hash>/sess_<id>/` (`session.json` + `messages.jsonl`,
//!   subagent runs in `sub-executions/*.jsonl`), written by CLI 3.x and IDE 1.0.
//! - `cli2`: `~/.kiro/sessions/cli/<id>.json` + `<id>.jsonl` (CLI 2.x).
//! - `cli-db` / `cli1`: `<data dir>/kiro-cli/data.sqlite3`, tables `conversations_v2` (CLI 2.x
//!   TUI) and `conversations` (CLI 1.x, one conversation per directory, keyed by its path).
//! - `ide`: the IDE 0.x `globalStorage/kiro.kiroagent/` (`<hash>/<exec>.chat` and
//!   `workspace-sessions/<base64 path>/<id>.json`); these reopen in the IDE only.
//!
//! See `.scratch/aigrep/research/harness-store-kiro.md`. No schema is published; the shapes
//! come from the vendor's export docs and third-party readers.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use chrono::{DateTime, TimeZone, Utc};
use regex::Regex;
use rusqlite::{Connection, OpenFlags};
use serde_json::Value;

use super::antigravity::file_uri_path;
use super::beside::if_any;
use super::common::{
    append, by_use, json_beside, mtime, parse_ts, split_fences, str_at, ParseErrors,
    SUBAGENT_RESUME_OFF,
};
use super::tool_calls::{args_value, tool_call};
use super::{Adapter, AdapterWarning, Listing, Lost, Sink, StoreFile};
use crate::model::{
    AdapterInfo, Family, HarnessId, Message, ResumeSpec, Role, Session, SessionKey, SessionKind,
    StoreDesc, Support,
};
use crate::Env;

pub struct Kiro;

const RESUME_ID: ResumeSpec = ResumeSpec::Command {
    template: "kiro-cli chat --resume-id {id}",
    from_project: true,
};

static INFO: AdapterInfo = AdapterInfo {
    id: HarnessId::Kir,
    name: "Kiro",
    family: Family::Editors,
    support: Support::Partial,
    stores: &[
        StoreDesc {
            id: "v3",
            label: "~/.kiro/sessions",
            priority: 5,
            resume: RESUME_ID,
        },
        StoreDesc {
            id: "cli2",
            label: "~/.kiro/sessions/cli (CLI 2.x)",
            priority: 4,
            resume: RESUME_ID,
        },
        StoreDesc {
            id: "cli-db",
            label: "kiro-cli/data.sqlite3 (CLI 2.x)",
            priority: 3,
            resume: RESUME_ID,
        },
        StoreDesc {
            id: "cli1",
            label: "kiro-cli/data.sqlite3 (CLI 1.x)",
            priority: 2,
            // One conversation per directory, resumed from that directory.
            resume: ResumeSpec::Command {
                template: "kiro-cli chat --resume",
                from_project: true,
            },
        },
        StoreDesc {
            id: "ide",
            label: "Kiro/User/globalStorage/kiro.kiroagent (IDE 0.x)",
            priority: 1,
            resume: ResumeSpec::Unavailable {
                reason: "IDE sessions reopen in the IDE only",
            },
        },
    ],
};

fn var_or(env: &Env, name: &str, default: PathBuf) -> PathBuf {
    env.var(name).map(PathBuf::from).unwrap_or(default)
}

fn sessions_root(env: &Env) -> PathBuf {
    var_or(env, "KIRO_HOME", env.home().join(".kiro")).join("sessions")
}

/// Every OS's location is probed (each exists only on its own OS), so one fixture layout
/// tests them all: Linux XDG data, macOS Application Support, Windows Local and Roaming.
fn data_dirs(env: &Env) -> Vec<PathBuf> {
    let home = env.home();
    let mut out = vec![
        var_or(env, "XDG_DATA_HOME", home.join(".local/share")),
        home.join("Library/Application Support"),
        var_or(env, "LOCALAPPDATA", home.join("AppData/Local")),
        var_or(env, "APPDATA", home.join("AppData/Roaming")),
    ];
    out.dedup();
    out
}

/// The CLI's SQLite stores: `kiro-cli`, or `amazon-q` before the rename.
fn databases(env: &Env) -> Vec<PathBuf> {
    let mut out = vec![];
    for dir in data_dirs(env) {
        for app in ["kiro-cli", "amazon-q"] {
            let db = dir.join(app).join("data.sqlite3");
            if db.is_file() && !out.contains(&db) {
                out.push(db);
            }
        }
    }
    out
}

/// The IDE's `kiro.kiroagent` folders: Linux, macOS, Windows and remote dev boxes.
fn agent_dirs(env: &Env) -> Vec<PathBuf> {
    let home = env.home();
    let users = [
        var_or(env, "XDG_CONFIG_HOME", home.join(".config")).join("Kiro/User"),
        home.join("Library/Application Support/Kiro/User"),
        var_or(env, "APPDATA", home.join("AppData/Roaming")).join("Kiro/User"),
        home.join(".kiro-server/data/User"),
    ];
    let mut out: Vec<PathBuf> = vec![];
    for user in users {
        let dir = user.join("globalStorage/kiro.kiroagent");
        if dir.is_dir() && !out.contains(&dir) {
            out.push(dir);
        }
    }
    out
}

fn has_ext(path: &Path, ext: &str) -> bool {
    path.extension().is_some_and(|e| e == ext)
}

impl Adapter for Kiro {
    fn info(&self) -> &'static AdapterInfo {
        &INFO
    }

    fn discover(&self, env: &Env, listing: &Listing) -> Vec<StoreFile> {
        let mut out = vec![];
        let root = sessions_root(env);
        for hash in listing.dirs(&root) {
            if hash.file_name().is_some_and(|n| n == "cli") {
                continue;
            }
            for sess in listing.dirs(&hash) {
                let named = sess
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("sess_"));
                let messages = sess.join("messages.jsonl");
                if !named {
                    continue;
                }
                let whole = messages.is_file();
                if whole {
                    out.push(StoreFile::file(messages, "v3"));
                }
                for sub in listing.entries(&sess.join("sub-executions")) {
                    if !has_ext(&sub, "jsonl") {
                        continue;
                    }
                    if whole {
                        out.push(StoreFile::file(sub, "v3"));
                    } else {
                        // Kiro doesn't list a session without its messages.
                        listing.pass_over(sub, None);
                    }
                }
            }
        }
        for path in listing.entries(&root.join("cli")) {
            if has_ext(&path, "jsonl") {
                out.push(StoreFile::file(path, "cli2"));
            }
        }
        for db in databases(env) {
            out.push(StoreFile::sqlite(db, "cli-db"));
        }
        for agent in agent_dirs(env) {
            for dir in listing.dirs(&agent) {
                if dir.file_name().is_some_and(|n| n == "workspace-sessions") {
                    for ws in listing.dirs(&dir) {
                        for path in listing.entries(&ws) {
                            let index = path.file_name().is_some_and(|n| n == "sessions.json");
                            if has_ext(&path, "json") && !index {
                                out.push(StoreFile::file(path, "ide"));
                            }
                        }
                    }
                } else {
                    for path in listing.entries(&dir) {
                        if has_ext(&path, "chat") {
                            out.push(StoreFile::file(path, "ide"));
                        }
                    }
                }
            }
        }
        out
    }

    fn beside(&self, file: &StoreFile) -> Vec<PathBuf> {
        let meta = match file.store {
            "v3" => session_folder(&file.path).map(|(dir, _)| dir.join("session.json")),
            "cli2" => Some(file.path.with_extension("json")),
            _ => None,
        };
        meta.and_then(if_any).into_iter().collect()
    }

    fn read(&self, file: &StoreFile, _env: &Env, out: &mut dyn Sink) {
        match file.store {
            "v3" => read_v3(file, out),
            "cli2" => read_cli2(file, out),
            "cli-db" => read_db(file, out),
            _ if has_ext(&file.path, "chat") => read_chat(file, out),
            _ => read_workspace_session(file, out),
        }
    }
}

// --- shared building blocks ------------------------------------------------------------------

/// Text from a string, an array of strings or blocks, or a block (`text`, `content`, `data`, …).
fn text_of(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Array(items) => {
            let mut out = String::new();
            for item in items {
                append(&mut out, &text_of(item));
            }
            out
        }
        Value::Object(map) => ["text", "content", "data", "message", "value", "Text"]
            .iter()
            .find_map(|k| map.get(*k))
            .map(text_of)
            .unwrap_or_default(),
        _ => String::new(),
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn read_text(file: &StoreFile, path: &Path, out: &mut dyn Sink) -> Option<String> {
    match fs::read(path) {
        Ok(bytes) => Some(String::from_utf8_lossy(&bytes).into_owned()),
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

/// JSON lines; a partial last line (the harness appends while running) is skipped silently.
fn json_lines(text: &str, name: &str, errors: &mut ParseErrors) -> Vec<Value> {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let mut out = vec![];
    for (n, line) in lines.iter().enumerate() {
        match serde_json::from_str::<Value>(line) {
            Ok(v) if v.is_object() => out.push(v),
            Ok(_) => errors.add(|| format!("{name} line {}: not an object", n + 1)),
            Err(_) if n + 1 == lines.len() && !text.ends_with('\n') => {}
            Err(e) => errors.add(|| format!("{name} line {}: {e}", n + 1)),
        }
    }
    out
}

/// Epoch seconds or milliseconds.
fn epoch(v: &Value) -> Option<DateTime<Utc>> {
    let n = v.as_f64()?;
    let ms = if n < 1e12 { n * 1000.0 } else { n };
    Utc.timestamp_millis_opt(ms as i64).single()
}

fn time(v: Option<&Value>) -> Option<DateTime<Utc>> {
    match v? {
        Value::String(s) => parse_ts(s),
        other => epoch(other),
    }
}

#[derive(Default)]
struct Builder {
    messages: Vec<Message>,
    times: Vec<DateTime<Utc>>,
    models: Vec<String>,
    /// The message tool output is appended to.
    last_tool: Option<usize>,
}

impl Builder {
    fn push(
        &mut self,
        role: Role,
        ts: Option<DateTime<Utc>>,
        text: &str,
        lang: Option<String>,
        files: Vec<PathBuf>,
    ) -> Option<usize> {
        let text = text.trim_matches('\n');
        if text.trim().is_empty() {
            return None;
        }
        if let Some(t) = ts {
            self.times.push(t);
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
        Some(self.messages.len() - 1)
    }

    fn user(&mut self, ts: Option<DateTime<Utc>>, text: &str) {
        self.push(Role::User, ts, text.trim(), None, vec![]);
        self.last_tool = None;
    }

    fn agent(&mut self, ts: Option<DateTime<Utc>>, text: &str, model: Option<&str>) {
        for (role, lang, body) in split_fences(text) {
            if let Some(i) = self.push(role, ts, &body, lang, vec![]) {
                if let Some(m) = model {
                    self.messages[i].model = Some(m.to_owned());
                    self.models.push(m.to_owned());
                }
            }
        }
    }

    fn tool(&mut self, ts: Option<DateTime<Utc>>, name: &str, args: &Value) {
        let call = tool_call(name, args);
        self.last_tool = self.push(call.role, ts, &call.text, None, call.files);
    }

    /// Tool output goes on the call it answers; without one it is a `Tool` message.
    fn output(&mut self, ts: Option<DateTime<Utc>>, text: &str) {
        match self.last_tool {
            Some(i) => append(&mut self.messages[i].text, text),
            None => {
                self.push(Role::Tool, ts, text, None, vec![]);
            }
        }
    }
}

struct Head {
    id: String,
    project: Option<PathBuf>,
    title: Option<String>,
    model: Option<String>,
    started: Option<DateTime<Utc>>,
    updated: Option<DateTime<Utc>>,
}

fn session(file: &StoreFile, store: &'static str, head: Head, b: Builder) -> Option<Session> {
    if b.messages.is_empty() {
        return None;
    }
    let fallback = mtime(&file.path);
    let mut models = by_use(&b.models);
    if let Some(m) = head.model.filter(|m| !models.contains(m)) {
        models.push(m);
    }
    let title = head.title.filter(|t| !t.trim().is_empty()).or_else(|| {
        b.messages
            .iter()
            .find(|m| m.role == Role::User)
            .and_then(|m| m.text.lines().find(|l| !l.trim().is_empty()))
            .map(|l| l.trim().chars().take(100).collect())
    });
    Some(Session {
        key: SessionKey {
            harness: HarnessId::Kir,
            id: head.id,
        },
        synthetic_id: false,
        store,
        source_path: file.path.clone(),
        project: head.project,
        title,
        branch: None,
        models,
        started: head
            .started
            .or_else(|| b.times.iter().min().copied())
            .unwrap_or(fallback),
        updated: head
            .updated
            .or_else(|| b.times.iter().max().copied())
            .unwrap_or(fallback),
        kind: SessionKind::Main,
        parent: None,
        forked_from: None,
        imported_from: None,
        resume_off: None,
        messages: b.messages,
    })
}

// --- v3: sess_<id>/ ---------------------------------------------------------------------------

/// The `sess_<id>` folder a transcript is in, and whether it is one of its `sub-executions`.
fn session_folder(transcript: &Path) -> Option<(&Path, bool)> {
    let dir = transcript.parent()?;
    if dir.file_name().is_some_and(|n| n == "sub-executions") {
        Some((dir.parent()?, true))
    } else {
        Some((dir, false))
    }
}

fn read_v3(file: &StoreFile, out: &mut dyn Sink) {
    let Some((sess_dir, sub)) = session_folder(&file.path) else {
        return;
    };
    let mut errors = ParseErrors::default();
    let Ok(meta) = json_beside(&sess_dir.join("session.json"), &mut errors, out) else {
        return;
    };
    let meta = meta.unwrap_or(Value::Null);
    let dir_id = file_name(sess_dir);
    let sess_id = str_at(&meta, "id")
        .map(str::to_owned)
        .unwrap_or_else(|| dir_id.strip_prefix("sess_").unwrap_or(&dir_id).to_owned());
    let project = meta
        .get("workspacePaths")
        .and_then(|p| p.get(0))
        .and_then(Value::as_str)
        .map(PathBuf::from);
    let model = str_at(&meta, "modelId").map(str::to_owned);

    let Some(text) = read_text(file, &file.path, out) else {
        return;
    };
    let mut b = Builder::default();
    for event in json_lines(&text, &file_name(&file.path), &mut errors) {
        let ts = time(event.get("timestamp"));
        let p = event.get("payload").unwrap_or(&Value::Null);
        let content = p.get("content").map(text_of).unwrap_or_default();
        match str_at(p, "type").unwrap_or_default() {
            "user" => b.user(ts, &content),
            "assistant" if str_at(p, "operationType") != Some("Reasoning") => {
                b.agent(ts, &content, model.as_deref())
            }
            "tool_call" => {
                let name = str_at(p, "toolName")
                    .or_else(|| str_at(p, "name"))
                    .unwrap_or("tool");
                let args = args_value(
                    p.get("args")
                        .or_else(|| p.get("input"))
                        .or_else(|| p.get("arguments")),
                );
                b.tool(ts, name, &args);
            }
            "tool_result" => b.output(ts, &content),
            _ => {}
        }
    }
    let s = if sub {
        let head = Head {
            id: file
                .path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            project,
            title: None,
            model,
            started: None,
            updated: None,
        };
        session(file, "v3", head, b).map(|mut s| {
            s.kind = SessionKind::Subagent;
            s.parent = Some(SessionKey {
                harness: HarnessId::Kir,
                id: sess_id,
            });
            s.resume_off = Some(SUBAGENT_RESUME_OFF.to_owned());
            s
        })
    } else {
        let head = Head {
            id: sess_id,
            project,
            title: str_at(&meta, "title").map(str::to_owned),
            model,
            started: time(meta.get("createdAt")),
            updated: time(meta.get("lastModifiedAt")),
        };
        session(file, "v3", head, b)
    };
    let named = sub || str_at(&meta, "id").is_some();
    errors.report(Lost::unless(named && s.is_some()), out);
    if let Some(s) = s {
        out.session(s);
    }
}

// --- CLI 2.x: sessions/cli/<id>.{json,jsonl} -------------------------------------------------

fn read_cli2(file: &StoreFile, out: &mut dyn Sink) {
    let mut errors = ParseErrors::default();
    let Ok(meta) = json_beside(&file.path.with_extension("json"), &mut errors, out) else {
        return;
    };
    let meta = meta.unwrap_or(Value::Null);
    let Some(text) = read_text(file, &file.path, out) else {
        return;
    };
    let model = meta
        .pointer("/session_state/rts_model_state/model_info/model_id")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let mut b = Builder::default();
    for record in json_lines(&text, &file_name(&file.path), &mut errors) {
        let data = record.get("data").unwrap_or(&Value::Null);
        let ts = time(data.pointer("/meta/timestamp"));
        let blocks = data.get("content").and_then(Value::as_array);
        match str_at(&record, "kind").unwrap_or_default() {
            "Prompt" => b.user(ts, &data.get("content").map(text_of).unwrap_or_default()),
            "AssistantMessage" => {
                for block in blocks.into_iter().flatten() {
                    let d = block.get("data").unwrap_or(&Value::Null);
                    match str_at(block, "kind") {
                        Some("text") => b.agent(ts, &text_of(d), model.as_deref()),
                        Some("toolUse") => {
                            let name = str_at(d, "name").unwrap_or("tool");
                            b.tool(
                                ts,
                                name,
                                &args_value(d.get("input").or_else(|| d.get("args"))),
                            );
                        }
                        _ => {}
                    }
                }
            }
            "ToolResults" => {
                for item in blocks.into_iter().flatten() {
                    b.output(ts, &text_of(item));
                }
            }
            _ => {}
        }
    }
    let head = Head {
        id: str_at(&meta, "session_id")
            .map(str::to_owned)
            .unwrap_or_else(|| {
                file.path
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned()
            }),
        project: str_at(&meta, "cwd").map(PathBuf::from),
        title: str_at(&meta, "title").map(str::to_owned),
        model,
        started: time(meta.get("created_at")),
        updated: time(meta.get("updated_at")),
    };
    let s = session(file, "cli2", head, b);
    let named = str_at(&meta, "session_id").is_some();
    errors.report(Lost::unless(named && s.is_some()), out);
    if let Some(s) = s {
        out.session(s);
    }
}

// --- CLI SQLite: conversations (1.x) and conversations_v2 (2.x) ------------------------------

fn read_db(file: &StoreFile, out: &mut dyn Sink) {
    let opened = match &file.snapshot {
        // The snapshot is aigrep's own copy: opening it read-write lets SQLite replay its WAL.
        Some(copy) => Connection::open_with_flags(copy, OpenFlags::SQLITE_OPEN_READ_WRITE),
        None => Connection::open_with_flags(&file.path, OpenFlags::SQLITE_OPEN_READ_ONLY),
    };
    let conn = match opened {
        Ok(c) => c,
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
    let has = |t: &str| {
        conn.query_row(
            "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1",
            [t],
            |_| Ok(()),
        )
        .is_ok()
    };
    let (v1, v2) = (has("conversations"), has("conversations_v2"));
    if !v1 && !v2 {
        out.warning(
            AdapterWarning::UnknownSchema {
                version: "kiro-cli database without conversation tables".into(),
            },
            Lost::Unknown,
        );
        return;
    }
    let mut errors = ParseErrors::default();
    let mut lost = Lost::Nothing;
    // (cwd, id, value, created ms, updated ms)
    type Row = (String, Option<String>, String, Option<i64>, Option<i64>);
    let queries: [(bool, &'static str, &str); 2] = [
        (v1, "cli1", "SELECT key, NULL, value, NULL, NULL FROM conversations ORDER BY rowid"),
        (
            v2,
            "cli-db",
            "SELECT key, conversation_id, value, created_at, updated_at FROM conversations_v2 ORDER BY created_at, rowid",
        ),
    ];
    for (present, store, sql) in queries {
        if !present {
            continue;
        }
        let rows: Vec<Row> = match conn.prepare(sql).and_then(|mut s| {
            s.query_map([], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
            })?
            .collect()
        }) {
            Ok(rows) => rows,
            Err(e) => {
                out.warning(
                    AdapterWarning::UnknownSchema {
                        version: format!("kiro-cli {store} table: {e}"),
                    },
                    Lost::Unknown,
                );
                continue;
            }
        };
        for (cwd, id, value, created, updated) in rows {
            let value: Value = match serde_json::from_str(&value) {
                Ok(v) => v,
                Err(e) => {
                    errors.add(|| format!("{store} row {}: {e}", id.as_deref().unwrap_or(&cwd)));
                    lost.add(id.map_or(Lost::Unknown, Lost::session));
                    continue;
                }
            };
            let Some(id) = id.or_else(|| str_at(&value, "conversation_id").map(str::to_owned))
            else {
                errors.add(|| format!("{store} row {cwd}: no conversation id"));
                lost.add(Lost::Unknown);
                continue;
            };
            let model = value
                .pointer("/model_info/model_id")
                .or_else(|| value.get("model"))
                .and_then(Value::as_str)
                .map(str::to_owned);
            let mut b = Builder::default();
            let history = value.get("history").and_then(Value::as_array);
            for entry in history.into_iter().flatten() {
                let (user, assistant) = match entry {
                    Value::Array(pair) => (pair.first(), pair.get(1)),
                    other => (other.get("user"), other.get("assistant")),
                };
                history_entry(&mut b, user, assistant, model.as_deref());
            }
            if b.messages.is_empty() && history.is_none_or(|h| !h.is_empty()) {
                errors.add(|| format!("{store} row {id}: a history in an unknown format"));
                lost.add(Lost::session(id));
                continue;
            }
            let ms = |v: Option<i64>| v.and_then(|v| Utc.timestamp_millis_opt(v).single());
            let head = Head {
                id,
                project: (!cwd.is_empty()).then(|| PathBuf::from(&cwd)),
                title: None,
                model,
                started: ms(created),
                updated: ms(updated),
            };
            if let Some(s) = session(file, store, head, b) {
                out.session(s);
            }
        }
    }
    errors.report(lost, out);
}

/// One `ConversationState.history` entry (Amazon Q CLI shape): a user message (prompt or tool
/// results) and the assistant's reply (a response, or text plus tool uses).
fn history_entry(
    b: &mut Builder,
    user: Option<&Value>,
    assistant: Option<&Value>,
    model: Option<&str>,
) {
    let user = user.unwrap_or(&Value::Null);
    let ts = time(user.get("timestamp"));
    let content = user.get("content").unwrap_or(&Value::Null);
    if let Some(prompt) = content.pointer("/Prompt/prompt").and_then(Value::as_str) {
        b.user(ts, prompt);
    }
    let results = content
        .pointer("/ToolUseResults/tool_use_results")
        .and_then(Value::as_array);
    for result in results.into_iter().flatten() {
        b.output(ts, &result.get("content").map(text_of).unwrap_or_default());
    }
    let a = assistant.unwrap_or(&Value::Null);
    if let Some(r) = a.get("Response") {
        b.agent(
            ts,
            &r.get("content").map(text_of).unwrap_or_default(),
            model,
        );
    } else if let Some(t) = a.get("ToolUse") {
        b.agent(
            ts,
            &t.get("content").map(text_of).unwrap_or_default(),
            model,
        );
        for tu in t
            .get("tool_uses")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let name = str_at(tu, "name").unwrap_or("tool");
            b.tool(ts, name, &args_value(tu.get("args")));
        }
    } else if let Some(text) = a.pointer("/content/Text").and_then(Value::as_str) {
        b.agent(ts, text, model);
    }
}

// --- IDE 0.x: globalStorage/kiro.kiroagent ------------------------------------------------------

fn read_json(file: &StoreFile, out: &mut dyn Sink) -> Option<Value> {
    let text = read_text(file, &file.path, out)?;
    match serde_json::from_str(&text) {
        Ok(v) => Some(v),
        Err(e) => {
            let mut errors = ParseErrors::default();
            errors.add(|| format!("{}: {e}", file_name(&file.path)));
            errors.report(Lost::Unknown, out);
            None
        }
    }
}

/// `<User>/workspaceStorage/<hash>/workspace.json`'s folder, for `<User>/globalStorage/kiro.kiroagent/<hash>/x.chat`.
fn chat_project(path: &Path) -> Option<PathBuf> {
    let hash_dir = path.parent()?;
    let user = hash_dir.parent()?.parent()?.parent()?;
    let ws = user
        .join("workspaceStorage")
        .join(hash_dir.file_name()?)
        .join("workspace.json");
    let v: Value = serde_json::from_str(&fs::read_to_string(ws).ok()?).ok()?;
    str_at(&v, "folder").map(file_uri_path)
}

fn tool_use_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?s)<tool_use>(.*?)(?:</tool_use>|$)").unwrap())
}

fn tag_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"<[^>]*>").unwrap())
}

fn read_chat(file: &StoreFile, out: &mut dyn Sink) {
    let Some(v) = read_json(file, out) else {
        return;
    };
    let meta = v.get("metadata").unwrap_or(&Value::Null);
    let model = str_at(meta, "modelId").filter(|m| !m.is_empty() && *m != "auto");
    let start = time(meta.get("startTime"));
    let mut b = Builder::default();
    for m in v
        .get("chat")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let text = m.get("content").map(text_of).unwrap_or_default();
        match str_at(m, "role").unwrap_or_default() {
            "human" | "user" if !text.trim_start().starts_with("<identity>") => {
                b.user(start, &text)
            }
            "bot" | "assistant" => {
                // Tool calls are inline `<tool_use>` blocks in the reply.
                let mut rest = 0;
                for cap in tool_use_re().captures_iter(&text) {
                    let whole = cap.get(0).unwrap();
                    b.agent(start, &text[rest..whole.start()], model);
                    let call = tag_re().replace_all(&cap[1], " ");
                    let call = call.split_whitespace().collect::<Vec<_>>().join(" ");
                    b.last_tool = b.push(Role::Tool, start, &call, None, vec![]);
                    rest = whole.end();
                }
                b.agent(start, &text[rest..], model);
            }
            "tool" => b.output(start, &text),
            _ => {}
        }
    }
    let head = Head {
        id: str_at(&v, "executionId")
            .map(str::to_owned)
            .unwrap_or_else(|| {
                file.path
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned()
            }),
        project: chat_project(&file.path),
        title: None,
        model: model.map(str::to_owned),
        started: start,
        updated: time(meta.get("endTime")).or(start),
    };
    if let Some(s) = session(file, "ide", head, b) {
        out.session(s);
    }
}

/// Base64 (standard or URL-safe, padding optional), as the workspace folder names use.
fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let mut out = vec![];
    let (mut acc, mut bits) = (0u32, 0);
    for c in s.trim_end_matches('=').bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

fn read_workspace_session(file: &StoreFile, out: &mut dyn Sink) {
    let Some(v) = read_json(file, out) else {
        return;
    };
    let model = str_at(&v, "selectedModel");
    let mut b = Builder::default();
    for item in v
        .get("history")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let m = item.get("message").unwrap_or(&Value::Null);
        let text = m.get("content").map(text_of).unwrap_or_default();
        match str_at(m, "role").unwrap_or_default() {
            "user" => b.user(None, &text),
            // "On it." is a placeholder while an execution runs.
            "assistant" if text.trim() != "On it." => b.agent(None, &text, model),
            _ => {}
        }
    }
    let project = str_at(&v, "workspaceDirectory")
        .map(PathBuf::from)
        .or_else(|| {
            let dir = file.path.parent()?.file_name()?.to_str()?;
            let bytes = base64_decode(dir)?;
            Some(PathBuf::from(String::from_utf8(bytes).ok()?))
        });
    let head = Head {
        id: str_at(&v, "sessionId")
            .map(str::to_owned)
            .unwrap_or_else(|| {
                file.path
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned()
            }),
        project,
        title: str_at(&v, "title").map(str::to_owned),
        model: model.map(str::to_owned),
        started: None,
        updated: None,
    };
    if let Some(s) = session(file, "ide", head, b) {
        out.session(s);
    }
}
