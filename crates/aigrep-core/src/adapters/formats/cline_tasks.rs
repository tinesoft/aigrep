//! The Cline-style task format, shared by Cline (`cln`, editor and `~/.cline/data` stores) and
//! Kilo Code's legacy extension (`kil`, a Roo fork of Cline).
//!
//! A task is a folder `tasks/<id>/` holding `ui_messages.json` (the rendered transcript, read
//! first), `api_conversation_history.json` (the model's view, read when there is no UI file, and
//! for the environment details that name the project and branch) and `task_metadata.json`
//! (models). The store root may hold `state/taskHistory.json`, one item per task. See
//! `.scratch/aigrep/research/harness-store-cline.md` and `harness-store-kilo-code.md`.

use std::collections::HashMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

use chrono::{DateTime, Utc};
use serde_json::Value;

use crate::adapters::common::{
    append, by_use, mtime, sorted_dirs, split_fences, str_at, ParseErrors,
};
use crate::adapters::{AdapterWarning, Sink, StoreFile};
use crate::model::{HarnessId, Message, Role, Session, SessionKey, SessionKind};
use crate::Env;

const UI: &str = "ui_messages.json";
const API: &str = "api_conversation_history.json";

/// The `User` folders of VS Code-family editors, on every OS (macOS `Library/Application
/// Support`, Linux `$XDG_CONFIG_HOME`, Windows `%APPDATA%`) and their remote servers.
pub(in crate::adapters) fn editor_user_dirs(env: &Env) -> Vec<PathBuf> {
    const EDITORS: [&str; 6] = [
        "Code",
        "Code - Insiders",
        "Cursor",
        "Windsurf",
        "VSCodium",
        "Antigravity",
    ];
    const SERVERS: [&str; 4] = [
        ".vscode-server",
        ".vscode-server-insiders",
        ".cursor-server",
        ".windsurf-server",
    ];
    let home = env.home();
    let mut bases = vec![
        env.var("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join("AppData/Roaming")),
        home.join("Library/Application Support"),
        env.var("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config")),
    ];
    bases.dedup();
    let mut out: Vec<PathBuf> = bases
        .iter()
        .flat_map(|b| EDITORS.iter().map(move |e| b.join(e).join("User")))
        .chain(SERVERS.iter().map(|s| home.join(s).join("data/User")))
        .collect();
    out.dedup();
    out
}

/// One store file per task under `<root>/tasks/`: its UI messages, else its API history.
pub(in crate::adapters) fn discover_tasks(root: &Path, store: &'static str) -> Vec<StoreFile> {
    sorted_dirs(&root.join("tasks"))
        .into_iter()
        .filter_map(|dir| [UI, API].iter().map(|f| dir.join(f)).find(|p| p.is_file()))
        .map(|p| StoreFile::file(p, store))
        .collect()
}

/// Reads one task (the store file is a file inside its folder).
pub(in crate::adapters) fn read_task(file: &StoreFile, harness: HarnessId, out: &mut dyn Sink) {
    let Some(dir) = file.path.parent() else {
        return;
    };
    let id = dir
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let mut errors = ParseErrors::default();
    let mut load = |name: &str| -> Result<Option<Value>, ()> {
        let path = dir.join(name);
        match fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str(&text) {
                Ok(v) => Ok(Some(v)),
                Err(e) => {
                    errors.add(|| format!("{id}/{name}: {e}"));
                    Ok(None)
                }
            },
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => {
                out.warning(AdapterWarning::StoreUnreadable {
                    path: path.clone(),
                    why: e.to_string(),
                });
                Err(())
            }
        }
    };
    let (Ok(ui), Ok(api), Ok(meta)) = (load(UI), load(API), load("task_metadata.json")) else {
        return errors.report(out);
    };
    let item = dir
        .parent()
        .and_then(Path::parent)
        .and_then(|root| history(root).get(&id).cloned())
        .unwrap_or(Value::Null);

    let mut t = Transcript::default();
    let mut env_details = String::new();
    if let Some(Value::Array(api)) = &api {
        if let Some(first) = api.iter().find(|m| str_at(m, "role") == Some("user")) {
            env_details = content_text(first.get("content"));
        }
    }
    match (&ui, &api) {
        (Some(Value::Array(ui)), _) => {
            for (i, m) in ui.iter().enumerate() {
                if env_details.is_empty() && str_at(m, "say") == Some("api_req_started") {
                    let req = str_at(m, "text").and_then(|t| serde_json::from_str::<Value>(t).ok());
                    env_details = req
                        .as_ref()
                        .and_then(|r| str_at(r, "request"))
                        .unwrap_or_default()
                        .to_owned();
                }
                t.ui(m, i == 0);
            }
        }
        (_, Some(Value::Array(api))) => api.iter().for_each(|m| t.api(m)),
        _ => return errors.report(out), // nothing readable: the parse error says why
    }

    let mut uses: Vec<String> = meta
        .as_ref()
        .and_then(|m| m.get("model_usage"))
        .and_then(Value::as_array)
        .map(|u| {
            u.iter()
                .filter_map(|u| str_at(u, "model_id"))
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    if uses.is_empty() {
        uses.extend(str_at(&item, "modelId").map(str::to_owned));
    }
    if uses.is_empty() {
        uses = t.messages.iter().filter_map(|m| m.model.clone()).collect();
    }
    let project = [
        "cwdOnTaskInitialization",
        "workspace",
        "shadowGitConfigWorkTree",
    ]
    .iter()
    .find_map(|k| str_at(&item, k).filter(|p| !p.is_empty()))
    .map(str::to_owned)
    .or_else(|| working_dir(&env_details));
    let title = str_at(&item, "task")
        .or_else(|| {
            t.messages
                .iter()
                .find(|m| m.role == Role::User)
                .map(|m| m.text.as_str())
        })
        .and_then(|t| t.lines().find(|l| !l.trim().is_empty()))
        .map(|l| l.trim().to_owned());
    let ts: Vec<DateTime<Utc>> = t.messages.iter().filter_map(|m| m.ts).collect();
    let started = ts
        .iter()
        .min()
        .copied()
        .or_else(|| {
            item.get("ts")
                .and_then(Value::as_i64)
                .and_then(DateTime::from_timestamp_millis)
        })
        .or_else(|| id.parse().ok().and_then(DateTime::from_timestamp_millis))
        .unwrap_or_else(|| mtime(&file.path));
    let updated = ts.iter().max().copied().unwrap_or(started).max(started);
    out.session(Session {
        key: SessionKey { harness, id },
        synthetic_id: false,
        store: file.store,
        source_path: file.path.clone(),
        project: project.map(PathBuf::from),
        title,
        branch: git_branch(&env_details),
        models: by_use(&uses),
        started,
        updated,
        kind: SessionKind::Main,
        parent: None,
        forked_from: None,
        imported_from: None,
        resume_off: None,
        messages: t.messages,
    });
    errors.report(out);
}

type History = Arc<HashMap<String, Value>>;
/// taskHistory.json path → (mtime, size, parsed items).
type HistoryCache = Mutex<HashMap<PathBuf, (SystemTime, u64, History)>>;

/// `<root>/state/taskHistory.json` by task id, parsed once per (path, mtime, size): every task of
/// a store looks itself up in the same file.
fn history(root: &Path) -> History {
    static CACHE: OnceLock<HistoryCache> = OnceLock::new();
    let path = root.join("state/taskHistory.json");
    let Ok(meta) = fs::metadata(&path) else {
        return History::default();
    };
    let key = (
        meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
        meta.len(),
    );
    let cache = CACHE.get_or_init(Default::default);
    if let Some((m, l, h)) = cache.lock().ok().and_then(|c| c.get(&path).cloned()) {
        if (m, l) == key {
            return h;
        }
    }
    let items: Vec<Value> = fs::read_to_string(&path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let map: History = Arc::new(
        items
            .into_iter()
            .filter_map(|i| Some((str_at(&i, "id")?.to_owned(), i)))
            .collect(),
    );
    if let Ok(mut c) = cache.lock() {
        c.insert(path, (key.0, key.1, map.clone()));
    }
    map
}

/// The text of a message's content: a string, or its text blocks joined.
pub(in crate::adapters) fn content_text(content: Option<&Value>) -> String {
    match content {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(blocks)) => blocks
            .iter()
            .filter(|b| str_at(b, "type") == Some("text"))
            .filter_map(|b| str_at(b, "text"))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

/// The user's own words: environment details dropped, a `<task>`/`<feedback>` wrapper removed.
pub(in crate::adapters) fn user_words(text: &str) -> String {
    let mut text = text.to_owned();
    while let Some(start) = text.find("<environment_details>") {
        let end = text[start..]
            .find("</environment_details>")
            .map_or(text.len(), |e| start + e + "</environment_details>".len());
        text.replace_range(start..end, "");
    }
    let mut text = text.trim();
    for tag in ["task", "feedback", "user_message"] {
        let (open, close) = (format!("<{tag}>"), format!("</{tag}>"));
        if let Some(inner) = text
            .strip_prefix(&open)
            .and_then(|t| t.strip_suffix(&close))
        {
            text = inner.trim();
        }
    }
    text.to_owned()
}

/// `# Current Working Directory (<path>) Files` (Cline) or `# Current Workspace Directory`
/// (Roo / Kilo) in the environment details.
fn working_dir(env_details: &str) -> Option<String> {
    [
        "# Current Working Directory (",
        "# Current Workspace Directory (",
    ]
    .iter()
    .find_map(|open| {
        let start = env_details.find(open)? + open.len();
        let line = env_details[start..].lines().next()?;
        let end = line.rfind(')')?;
        Some(line[..end].to_owned())
    })
    .filter(|p| !p.is_empty())
}

/// `"latestGitBranchName": "<branch>"` in the `# Workspace Configuration` JSON.
pub(in crate::adapters) fn git_branch(text: &str) -> Option<String> {
    let key = "\"latestGitBranchName\"";
    let rest = &text[text.find(key)? + key.len()..];
    let rest = rest
        .trim_start()
        .strip_prefix(':')?
        .trim_start()
        .strip_prefix('"')?;
    let branch = &rest[..rest.find('"')?];
    (!branch.is_empty()).then(|| branch.to_owned())
}

#[derive(Default)]
struct Transcript {
    messages: Vec<Message>,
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

    fn agent(&mut self, ts: Option<DateTime<Utc>>, model: Option<&str>, text: &str) {
        for (role, lang, text) in split_fences(text) {
            self.push(role, ts, model, &text);
            if let Some(m) = self.messages.last_mut() {
                m.lang = lang;
            }
        }
    }

    /// One `ui_messages.json` entry (`say` or `ask`). Roo forks say the task as `text` first.
    fn ui(&mut self, m: &Value, first: bool) {
        let kind = str_at(m, "say").or_else(|| str_at(m, "ask")).unwrap_or("");
        let text = str_at(m, "text").unwrap_or("");
        let ts = m
            .get("ts")
            .and_then(Value::as_i64)
            .and_then(DateTime::from_timestamp_millis);
        let model = m.get("modelInfo").and_then(|i| str_at(i, "modelId"));
        match kind {
            "task" | "user_feedback" => self.push(Role::User, ts, None, text),
            "text" if first => self.push(Role::User, ts, None, text),
            "text" | "completion_result" => self.agent(ts, model, text),
            "followup" | "plan_mode_respond" => {
                let json = serde_json::from_str::<Value>(text).ok();
                let said = json
                    .as_ref()
                    .and_then(|j| str_at(j, "question").or_else(|| str_at(j, "response")));
                self.agent(ts, model, said.unwrap_or(text));
            }
            "command" => self.push(Role::Shell, ts, None, text),
            "command_output" => match self.messages.last_mut() {
                Some(last) if last.role == Role::Shell => append(&mut last.text, text),
                _ => self.push(Role::Shell, ts, None, text),
            },
            "tool" | "user_feedback_diff" => {
                let Ok(tool) = serde_json::from_str::<Value>(text) else {
                    return;
                };
                let name = str_at(&tool, "tool").unwrap_or("tool");
                let path = str_at(&tool, "path");
                let diff = matches!(
                    name,
                    "editedExistingFile" | "newFileCreated" | "appliedDiff" | "fileDeleted"
                ) || kind == "user_feedback_diff";
                let (role, mut body) = if diff {
                    (Role::Diff, path.unwrap_or_default().to_owned())
                } else {
                    (
                        Role::Tool,
                        format!("{name} {}", path.unwrap_or_default())
                            .trim_end()
                            .to_owned(),
                    )
                };
                let more = str_at(&tool, "diff").or_else(|| str_at(&tool, "content"));
                if more != path {
                    append(&mut body, more.unwrap_or_default());
                }
                let before = self.messages.len();
                self.push(role, ts, None, &body);
                if let Some(m) = self.messages.get_mut(before) {
                    m.files.extend(path.map(PathBuf::from));
                }
            }
            _ => {} // api_req_*, reasoning, checkpoints, errors, retired types
        }
    }

    /// One `api_conversation_history.json` message (Anthropic `MessageParam`).
    fn api(&mut self, m: &Value) {
        let ts = m
            .get("ts")
            .and_then(Value::as_i64)
            .and_then(DateTime::from_timestamp_millis);
        match str_at(m, "role") {
            Some("user") => {
                let text = user_words(&content_text(m.get("content")));
                self.push(Role::User, ts, None, &text);
            }
            Some("assistant") => match m.get("content") {
                Some(Value::Array(blocks)) => {
                    for b in blocks {
                        match str_at(b, "type") {
                            Some("text") => self.agent(ts, None, str_at(b, "text").unwrap_or("")),
                            Some("tool_use") => {
                                let name = str_at(b, "name").unwrap_or("tool");
                                let args: Vec<&str> = match b.get("input") {
                                    Some(Value::Object(i)) => {
                                        i.values().filter_map(Value::as_str).collect()
                                    }
                                    _ => vec![],
                                };
                                self.push(
                                    Role::Tool,
                                    ts,
                                    None,
                                    format!("{name} {}", args.join(" ")).trim_end(),
                                );
                            }
                            _ => {}
                        }
                    }
                }
                other => self.agent(ts, None, &content_text(other)),
            },
            _ => {}
        }
    }
}
