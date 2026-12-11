//! Qwen Code (`qwn`): one JSONL file of chat records per session, at
//! `<runtime base>/projects/<sanitized cwd>/chats/<id>.jsonl`, archived ones under `chats/archive/`.
//! The runtime base is `$QWEN_RUNTIME_DIR`, else `$QWEN_HOME`, else `~/.qwen` (on every OS). The
//! directory name is lossy, so the project comes from each record's `cwd`. A store relocated
//! by the `advanced.runtimeOutputDir` setting is not discovered.
//!
//! See `.scratch/aigrep/research/harness-store-qwen-code.md`.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde_json::Value;

use super::common::{
    append, by_use, mtime, parse_ts, read_jsonl, sorted_dirs, sorted_entries, split_fences, str_at,
    tool_text, ParseErrors,
};
use super::{Adapter, AdapterWarning, Sink, StoreFile};
use crate::model::{
    AdapterInfo, Family, HarnessId, Message, ResumeSpec, Role, Session, SessionKey, SessionKind,
    StoreDesc, Support,
};
use crate::Env;

pub struct QwenCode;

const RESUME: ResumeSpec = ResumeSpec::Command {
    template: "qwen --resume {id}",
    from_project: true,
};

static INFO: AdapterInfo = AdapterInfo {
    id: HarnessId::Qwn,
    name: "Qwen Code",
    family: Family::Oss,
    support: Support::Full,
    stores: &[
        StoreDesc {
            id: "chats",
            label: "~/.qwen/projects/*/chats",
            priority: 2,
            resume: RESUME,
        },
        StoreDesc {
            id: "archive",
            label: "~/.qwen/projects/*/chats/archive",
            priority: 1,
            resume: RESUME,
        },
    ],
};

/// User records that are not prompts.
const NOT_PROMPTS: &[&str] = &["agent_message", "agent_mention", "notification"];

fn expand(env: &Env, value: &str) -> PathBuf {
    match value.strip_prefix("~/").or(value.strip_prefix("~\\")) {
        Some(rest) => env.home().join(rest),
        None if value == "~" => env.home().clone(),
        None => PathBuf::from(value),
    }
}

/// The runtime base dirs that may hold sessions: the relocated one first, then the global one.
fn roots(env: &Env) -> Vec<PathBuf> {
    let global = env
        .var("QWEN_HOME")
        .map(|v| expand(env, v))
        .unwrap_or_else(|| env.home().join(".qwen"));
    let mut out: Vec<PathBuf> = env
        .var("QWEN_RUNTIME_DIR")
        .map(|v| expand(env, v))
        .into_iter()
        .collect();
    if !out.contains(&global) {
        out.push(global);
    }
    out
}

/// `<uuid>.jsonl`, not a sidecar (`<id>.title.json`, `<id>.runtime.json`, `*.jsonl.maintenance`).
fn is_session(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    name.strip_suffix(".jsonl").is_some_and(|stem| {
        (32..=36).contains(&stem.len()) && stem.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
    }) && path.is_file()
}

impl Adapter for QwenCode {
    fn info(&self) -> &'static AdapterInfo {
        &INFO
    }

    fn discover(&self, env: &Env) -> Vec<StoreFile> {
        let mut out = vec![];
        for root in roots(env) {
            for project in sorted_dirs(&root.join("projects")) {
                let chats = project.join("chats");
                for (dir, store) in [(chats.clone(), "chats"), (chats.join("archive"), "archive")] {
                    out.extend(
                        sorted_entries(&dir)
                            .into_iter()
                            .filter(|p| is_session(p))
                            .map(|p| StoreFile::file(p, store)),
                    );
                }
            }
        }
        out
    }

    fn read(&self, file: &StoreFile, _env: &Env, out: &mut dyn Sink) {
        let text = match fs::read(&file.path) {
            Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            Err(e) => {
                out.warning(AdapterWarning::StoreUnreadable {
                    path: file.path.clone(),
                    why: e.to_string(),
                });
                return;
            }
        };
        let mut chat = Chat::default();
        let mut errors = ParseErrors::default();
        read_jsonl(&text, &mut errors, |r| chat.record(r));
        errors.report(out);
        if let Some(header) = chat.managed {
            out.warning(AdapterWarning::UnknownSchema {
                version: format!("managed transcript ({header})"),
            });
            return;
        }
        let stem = file
            .path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let id = chat.id.clone().unwrap_or_else(|| stem.clone());
        let title = sidecar_title(&file.path.with_file_name(format!("{stem}.title.json")))
            .or(chat.title.clone());
        let started = chat.first_ts.unwrap_or_else(|| mtime(&file.path));
        out.session(Session {
            key: SessionKey {
                harness: HarnessId::Qwn,
                id,
            },
            synthetic_id: false,
            store: file.store,
            source_path: file.path.clone(),
            project: chat.cwd.clone().map(PathBuf::from),
            title,
            branch: chat.branch.clone(),
            models: by_use(&chat.model_uses),
            started,
            updated: chat.last_ts.unwrap_or(started).max(started),
            kind: SessionKind::Main,
            parent: None,
            forked_from: None,
            imported_from: None,
            resume_off: None,
            messages: chat.messages,
        });
    }
}

fn sidecar_title(path: &Path) -> Option<String> {
    let v: Value = serde_json::from_str(&fs::read_to_string(path).ok()?).ok()?;
    str_at(&v, "title")
        .filter(|t| !t.trim().is_empty())
        .map(str::to_owned)
}

#[derive(Default)]
struct Chat {
    id: Option<String>,
    cwd: Option<String>,
    branch: Option<String>,
    title: Option<String>,
    first_ts: Option<DateTime<Utc>>,
    last_ts: Option<DateTime<Utc>>,
    model_uses: Vec<String>,
    messages: Vec<Message>,
    /// Function call id → index of its message.
    calls: HashMap<String, usize>,
    /// The subtype of a Managed transcript header, which this adapter does not read.
    managed: Option<String>,
}

impl Chat {
    fn record(&mut self, r: &Value) {
        let ts = str_at(r, "timestamp").and_then(parse_ts);
        if let Some(ts) = ts {
            self.first_ts = Some(self.first_ts.map_or(ts, |f| f.min(ts)));
            self.last_ts = Some(self.last_ts.map_or(ts, |l| l.max(ts)));
        }
        if self.id.is_none() {
            self.id = str_at(r, "sessionId").map(str::to_owned);
        }
        if self.cwd.is_none() {
            self.cwd = str_at(r, "cwd").map(str::to_owned);
        }
        if let Some(b) = str_at(r, "gitBranch") {
            self.branch = Some(b.to_owned());
        }
        let subtype = str_at(r, "subtype");
        let parts = r
            .get("message")
            .and_then(|m| m.get("parts"))
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default();
        match str_at(r, "type") {
            Some("user") if !subtype.is_some_and(|s| NOT_PROMPTS.contains(&s)) => {
                let text = texts(parts);
                if !text.trim().is_empty() {
                    self.push(Role::User, ts, text, None);
                }
            }
            Some("assistant") => {
                let model = str_at(r, "model").map(str::to_owned);
                self.assistant(parts, ts, model);
            }
            Some("tool_result") => self.tool_result(r),
            Some("system") => match subtype {
                Some(s) if s.starts_with("managed_session_") => {
                    self.managed.get_or_insert_with(|| s.to_owned());
                }
                Some("custom_title") => {
                    let payload = r.get("systemPayload").unwrap_or(&Value::Null);
                    if let Some(t) = str_at(r, "title").or_else(|| str_at(payload, "title")) {
                        self.title = Some(t.to_owned());
                    }
                }
                _ => {} // compression, slash commands, model switches, …
            },
            _ => {}
        }
    }

    fn push(
        &mut self,
        role: Role,
        ts: Option<DateTime<Utc>>,
        text: String,
        model: Option<String>,
    ) -> usize {
        if let Some(m) = &model {
            self.model_uses.push(m.clone());
        }
        let idx = self.messages.len();
        self.messages.push(Message {
            idx: idx as u32,
            role,
            ts,
            model,
            text,
            lang: None,
            files: vec![],
        });
        idx
    }

    fn assistant(&mut self, parts: &[Value], ts: Option<DateTime<Utc>>, model: Option<String>) {
        let prose = texts(parts);
        for (role, lang, text) in split_fences(&prose) {
            let idx = self.push(role, ts, text, model.clone());
            self.messages[idx].lang = lang;
        }
        for call in parts.iter().filter_map(|p| p.get("functionCall")) {
            let name = str_at(call, "name").unwrap_or("tool");
            let args = call.get("args").unwrap_or(&Value::Null);
            let idx = if name == "run_shell_command" {
                let cmd = str_at(args, "command").unwrap_or_default().to_owned();
                self.push(Role::Shell, ts, cmd, model.clone())
            } else {
                let idx = self.push(Role::Tool, ts, tool_text(name, args), model.clone());
                if let Some(path) = ["file_path", "absolute_path", "path"]
                    .iter()
                    .find_map(|k| str_at(args, k))
                {
                    self.messages[idx].files.push(PathBuf::from(path));
                }
                idx
            };
            if let Some(id) = str_at(call, "id") {
                self.calls.insert(id.to_owned(), idx);
            }
        }
    }

    fn tool_result(&mut self, r: &Value) {
        let result = r.get("toolCallResult").unwrap_or(&Value::Null);
        let Some(&idx) = str_at(result, "callId").and_then(|id| self.calls.get(id)) else {
            return;
        };
        let display = result.get("resultDisplay").unwrap_or(&Value::Null);
        let msg = &mut self.messages[idx];
        if let Some(diff) = str_at(display, "fileDiff") {
            msg.role = Role::Diff;
            msg.text = diff.to_owned();
            if let Some(path) = str_at(display, "filePath").or_else(|| str_at(display, "fileName"))
            {
                let path = PathBuf::from(path);
                if !msg.files.contains(&path) {
                    msg.files.push(path);
                }
            }
        } else if str_at(display, "type") == Some("shell_result") {
            let output = str_at(display, "output").unwrap_or_default();
            append(&mut msg.text, output);
            if let Some(code) = display
                .get("exitCode")
                .and_then(Value::as_i64)
                .filter(|c| *c != 0)
            {
                append(&mut msg.text, &format!("[exit {code}]"));
            }
        } else if let Some(text) = display.as_str() {
            append(&mut msg.text, text);
        }
        if let Some(err) = result
            .get("error")
            .and_then(|e| e.as_str().or_else(|| str_at(e, "message")))
        {
            append(&mut msg.text, err);
        }
    }
}

/// The visible text parts, without reasoning (`thought: true`).
fn texts(parts: &[Value]) -> String {
    parts
        .iter()
        .filter(|p| p.get("thought").and_then(Value::as_bool) != Some(true))
        .filter_map(|p| str_at(p, "text"))
        .collect::<Vec<_>>()
        .join("\n")
}
