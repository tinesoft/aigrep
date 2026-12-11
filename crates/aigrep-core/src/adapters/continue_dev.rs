//! Continue (`cnt`): one pretty-printed JSON `Session` per file under
//! `$CONTINUE_GLOBAL_DIR|~/.continue/sessions/<id>.json`, shared by the VS Code and JetBrains
//! extensions and the `cn` CLI, plus the `sessions.json` index (title, creation time).
//!
//! See `.scratch/aigrep/research/harness-store-continue.md`. The schema is frozen (upstream is
//! unmaintained). It has no per-message timestamps and no branch; Continue rewrites files in
//! place, so a file read mid-write fails to parse and is reported, not indexed.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde_json::Value;

use super::common::{append, by_use, mtime, sorted_entries, split_fences, str_at, ParseErrors};
use super::{Adapter, AdapterWarning, Sink, StoreFile};
use crate::model::{
    AdapterInfo, Family, HarnessId, Message, ResumeSpec, Role, Session, SessionKey, SessionKind,
    StoreDesc, Support,
};
use crate::Env;

pub struct Continue;

static INFO: AdapterInfo = AdapterInfo {
    id: HarnessId::Cnt,
    name: "Continue",
    family: Family::Oss,
    support: Support::Partial,
    stores: &[StoreDesc {
        id: "sessions",
        label: "~/.continue/sessions",
        priority: 1,
        // `cn --resume` only reopens the newest session; `cn --fork {id}` starts a new one.
        resume: ResumeSpec::Unavailable {
            reason: "no resume by id · `cn --fork {id}` copies it into a new session",
        },
    }],
};

const INDEX: &str = "sessions.json";
const SHELL_TOOLS: &[&str] = &["run_terminal_command", "Bash"];
const EDIT_TOOLS: &[&str] = &[
    "edit_existing_file",
    "single_find_and_replace",
    "multi_edit",
    "create_new_file",
    "Edit",
    "MultiEdit",
    "Write",
];

fn sessions_dir(env: &Env) -> PathBuf {
    env.var("CONTINUE_GLOBAL_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| env.home().join(".continue"))
        .join("sessions")
}

impl Adapter for Continue {
    fn info(&self) -> &'static AdapterInfo {
        &INFO
    }

    fn discover(&self, env: &Env) -> Vec<StoreFile> {
        // Every `<id>.json`, not only the ones the index lists: Continue tolerates both.
        sorted_entries(&sessions_dir(env))
            .into_iter()
            .filter(|p| {
                p.extension().is_some_and(|e| e == "json")
                    && p.file_name().is_some_and(|n| n != INDEX)
                    && p.is_file()
            })
            .map(|p| StoreFile::file(p, "sessions"))
            .collect()
    }

    fn read(&self, file: &StoreFile, _env: &Env, out: &mut dyn Sink) {
        let bytes = match fs::read(&file.path) {
            Ok(bytes) => bytes,
            Err(e) => {
                out.warning(AdapterWarning::StoreUnreadable {
                    path: file.path.clone(),
                    why: e.to_string(),
                });
                return;
            }
        };
        let name = file.path.file_name().unwrap_or_default().to_string_lossy();
        let session: Value = match serde_json::from_slice(&bytes) {
            Ok(v) => v,
            Err(e) => {
                let mut errors = ParseErrors::default();
                errors.add(|| format!("{name}: {e}"));
                errors.report(out);
                return;
            }
        };
        let Some(history) = session.get("history").and_then(Value::as_array) else {
            out.warning(AdapterWarning::UnknownSchema {
                version: format!("{name}: no history"),
            });
            return;
        };
        // The file name is authoritative, as in Continue's own loader.
        let id = file
            .path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let entry = index_entry(&file.path, &id);
        let workspace = str_at(&session, "workspaceDirectory")
            .or_else(|| entry.as_ref().and_then(|e| str_at(e, "workspaceDirectory")));
        let project = workspace.and_then(workspace_path);
        let chat_model = str_at(&session, "chatModelTitle").map(str::to_owned);

        let mut t = Transcript {
            project: project.clone(),
            ..Transcript::default()
        };
        for item in history {
            t.item(item, chat_model.as_deref());
        }
        let mut uses = t.model_uses;
        uses.extend(chat_model);

        let modified = mtime(&file.path);
        let started = entry
            .as_ref()
            .and_then(|e| str_at(e, "dateCreated"))
            .and_then(|ms| ms.parse::<i64>().ok())
            .and_then(DateTime::<Utc>::from_timestamp_millis)
            .unwrap_or(modified);
        let title = str_at(&session, "title")
            .or_else(|| entry.as_ref().and_then(|e| str_at(e, "title")))
            .map(str::to_owned);
        out.session(Session {
            key: SessionKey {
                harness: HarnessId::Cnt,
                id,
            },
            synthetic_id: false,
            store: file.store,
            source_path: file.path.clone(),
            project,
            title,
            branch: None,
            models: by_use(&uses),
            started,
            updated: modified.max(started),
            kind: SessionKind::Main,
            parent: None,
            forked_from: None,
            imported_from: None,
            resume_off: None,
            messages: t.messages,
        });
    }
}

/// The session's entry in `sessions.json`. Legacy `session_id` entries are skipped, as Continue
/// does.
fn index_entry(session_file: &Path, id: &str) -> Option<Value> {
    let bytes = fs::read(session_file.with_file_name(INDEX)).ok()?;
    let index: Value = serde_json::from_slice(&bytes).ok()?;
    index
        .as_array()?
        .iter()
        .find(|e| str_at(e, "sessionId") == Some(id) && str_at(e, "session_id").is_none())
        .cloned()
}

/// `workspaceDirectory`: a plain path (CLI) or a URI (IDE). `file://` URIs are decoded, a
/// `vscode-remote://wsl+<distro>/…` URI gives the path inside the distro. Anything else, or an
/// empty value, is no project rather than an orphan.
fn workspace_path(dir: &str) -> Option<PathBuf> {
    if dir.is_empty() {
        return None;
    }
    if let Some(rest) = dir.strip_prefix("file://") {
        let path = percent_decode(rest.trim_start_matches(|c| c != '/'));
        // `/c:/Users/…` → `c:/Users/…`
        let path = match path.as_bytes() {
            [b'/', d, b':', ..] if d.is_ascii_alphabetic() => path[1..].to_owned(),
            _ => path,
        };
        return Some(PathBuf::from(path));
    }
    if let Some(rest) = dir.strip_prefix("vscode-remote://") {
        let (authority, path) = rest.split_once('/')?;
        return percent_decode(authority)
            .starts_with("wsl+")
            .then(|| PathBuf::from(percent_decode(&format!("/{path}"))));
    }
    if dir.contains("://") {
        return None;
    }
    Some(PathBuf::from(dir))
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes
            .get(i + 1..i + 3)
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match (bytes[i], hex) {
            (b'%', Some(b)) => {
                out.push(b);
                i += 3;
            }
            (b, _) => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[derive(Default)]
struct Transcript {
    project: Option<PathBuf>,
    messages: Vec<Message>,
    model_uses: Vec<String>,
    /// Tool call id → the message its output attaches to (None: output not shown).
    calls: HashMap<String, Option<usize>>,
    has_output: Vec<bool>,
}

impl Transcript {
    fn push(&mut self, role: Role, model: Option<&str>, text: String) -> usize {
        let idx = self.messages.len();
        self.messages.push(Message {
            idx: idx as u32,
            role,
            // Continue stores no per-message time.
            ts: None,
            model: model.map(str::to_owned),
            text,
            lang: None,
            files: vec![],
        });
        self.has_output.push(false);
        idx
    }

    fn item(&mut self, item: &Value, chat_model: Option<&str>) {
        let msg = item.get("message").unwrap_or(&Value::Null);
        let logged = item
            .get("promptLogs")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|l| str_at(l, "modelTitle"))
            .map(str::to_owned)
            .collect::<Vec<_>>();
        let model = logged.first().cloned().or(chat_model.map(str::to_owned));
        self.model_uses.extend(logged);
        match str_at(msg, "role") {
            Some("user") => {
                let text = content_text(msg.get("content"));
                if !text.trim().is_empty() {
                    self.push(Role::User, None, text);
                }
            }
            Some("assistant") => {
                for (role, lang, text) in split_fences(&content_text(msg.get("content"))) {
                    let idx = self.push(role, model.as_deref(), text);
                    self.messages[idx].lang = lang;
                }
                for call in msg
                    .get("toolCalls")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    self.tool_call(call, model.as_deref());
                }
                for state in item
                    .get("toolCallStates")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    let output: Vec<&str> = state
                        .get("output")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                        .filter_map(|o| str_at(o, "content"))
                        .collect();
                    if let Some(id) = str_at(state, "toolCallId") {
                        self.output(id, &output.join("\n"));
                    }
                }
            }
            Some("tool") => {
                if let Some(id) = str_at(msg, "toolCallId") {
                    self.output(id, &content_text(msg.get("content")));
                }
            }
            _ => {} // thinking (reasoning, not output), system
        }
    }

    fn tool_call(&mut self, call: &Value, model: Option<&str>) {
        let f = call.get("function").unwrap_or(&Value::Null);
        let name = str_at(f, "name").unwrap_or("tool");
        let args = str_at(f, "arguments")
            .and_then(|a| serde_json::from_str::<Value>(a).ok())
            .unwrap_or(Value::Null);
        let (idx, shows_output) = if SHELL_TOOLS.contains(&name) {
            let cmd = str_at(&args, "command").unwrap_or_default().to_owned();
            (self.push(Role::Shell, model, cmd), true)
        } else if EDIT_TOOLS.contains(&name) {
            (self.edit(&args, model), false)
        } else {
            (self.push(Role::Tool, model, tool_text(name, &args)), true)
        };
        if let Some(id) = str_at(call, "id") {
            self.calls
                .insert(id.to_owned(), shows_output.then_some(idx));
        }
    }

    /// No diff is stored: the file, then `-`/`+` lines made from the tool's arguments.
    fn edit(&mut self, args: &Value, model: Option<&str>) -> usize {
        let path = ["filepath", "file_path"]
            .iter()
            .find_map(|k| str_at(args, k))
            .unwrap_or_default();
        let mut text = path.to_owned();
        let mut pair = |e: &Value| {
            let old = str_at(e, "old_string");
            let new = ["new_string", "changes", "contents", "content"]
                .iter()
                .find_map(|k| str_at(e, k));
            for (sign, body) in [("-", old), ("+", new)] {
                for line in body.unwrap_or_default().lines() {
                    append(&mut text, &format!("{sign}{line}"));
                }
            }
        };
        match args.get("edits") {
            Some(Value::Array(edits)) => edits.iter().for_each(&mut pair),
            _ => pair(args),
        }
        let idx = self.push(Role::Diff, model, text);
        if !path.is_empty() {
            self.messages[idx].files = vec![self.abs(path)];
        }
        idx
    }

    fn abs(&self, path: &str) -> PathBuf {
        let windows_abs = path.as_bytes().get(1) == Some(&b':');
        match &self.project {
            Some(project) if Path::new(path).is_relative() && !windows_abs => project.join(path),
            _ => PathBuf::from(path),
        }
    }

    fn output(&mut self, call_id: &str, output: &str) {
        if let Some(Some(idx)) = self.calls.get(call_id).copied() {
            if !self.has_output[idx] && !output.trim().is_empty() {
                append(&mut self.messages[idx].text, output);
                self.has_output[idx] = true;
            }
        }
    }
}

/// A message's content: a string, or text parts.
fn content_text(content: Option<&Value>) -> String {
    match content {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(parts)) => parts
            .iter()
            .filter_map(|p| str_at(p, "text"))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

/// `name` followed by the tool's string arguments.
fn tool_text(name: &str, args: &Value) -> String {
    let values: Vec<&str> = match args {
        Value::Object(map) => map.values().filter_map(Value::as_str).collect(),
        _ => vec![],
    };
    format!("{name} {}", values.join(" ")).trim_end().to_owned()
}
