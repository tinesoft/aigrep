//! Cline (`cln`): three stores, deduplicated by id through store priority.
//!
//! - `editor`: legacy tasks in each VS Code-family editor's `globalStorage/saoudrizwan.claude-dev`
//!   (and the nightly `saoudrizwan.cline-nightly`), read by
//!   [`formats::cline_tasks`](super::formats::cline_tasks).
//! - `data`: legacy tasks of the standalone host in `~/.cline/data/tasks`, same format. Cline's
//!   own history lists this store first, so its copy of a shared id wins over the editor's.
//! - `sdk`: SDK sessions in `~/.cline/data/sessions/<id>/` (manifest + messages JSON). The only
//!   resumable store. `sessions.db` is just an index of the manifests and is never opened.
//!
//! Sessions Cline imported from another harness record `imported_from`; the original stays in
//! its own harness too. See `.scratch/aigrep/research/harness-store-cline.md`.

use std::collections::HashMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde_json::Value;

use super::beside::if_any;
use super::common::{
    append, by_use, mtime, parse_ts, split_fences, str_at, ParseErrors, SUBAGENT_RESUME_OFF,
};
use super::formats::cline_tasks::{
    beside_task, content_text, discover_tasks, editor_user_dirs, git_branch, read_task, user_words,
};
use super::{Adapter, AdapterWarning, Listing, Lost, Sink, StoreFile};
use crate::model::{
    AdapterInfo, Family, HarnessId, Message, ResumeSpec, Role, Session, SessionKey, SessionKind,
    StoreDesc, Support,
};
use crate::Env;

pub struct Cline;

const LEGACY: ResumeSpec = ResumeSpec::Unavailable {
    reason: "legacy Cline task · reopen it from Cline's task history panel",
};

static INFO: AdapterInfo = AdapterInfo {
    id: HarnessId::Cln,
    name: "Cline",
    family: Family::Oss,
    support: Support::Partial,
    stores: &[
        StoreDesc {
            id: "sdk",
            label: "~/.cline/data/sessions",
            priority: 3,
            resume: ResumeSpec::Command {
                template: "cline --id {id}",
                from_project: true,
            },
        },
        StoreDesc {
            id: "data",
            label: "~/.cline/data/tasks",
            priority: 2,
            resume: LEGACY,
        },
        StoreDesc {
            id: "editor",
            label: "editor globalStorage/saoudrizwan.claude-dev",
            priority: 1,
            resume: LEGACY,
        },
    ],
};

const EXTENSIONS: [&str; 2] = ["saoudrizwan.claude-dev", "saoudrizwan.cline-nightly"];

/// `CLINE_DATA_DIR`, else `$CLINE_DIR/data`, else `~/.cline/data`, on every OS.
fn data_dir(env: &Env) -> PathBuf {
    env.var("CLINE_DATA_DIR")
        .map(PathBuf::from)
        .or_else(|| env.var("CLINE_DIR").map(|d| Path::new(d).join("data")))
        .unwrap_or_else(|| env.home().join(".cline/data"))
}

impl Adapter for Cline {
    fn info(&self) -> &'static AdapterInfo {
        &INFO
    }

    fn discover(&self, env: &Env, listing: &Listing) -> Vec<StoreFile> {
        let data = data_dir(env);
        let mut out: Vec<StoreFile> = editor_user_dirs(env)
            .into_iter()
            .flat_map(|user| EXTENSIONS.map(|e| user.join("globalStorage").join(e)))
            .flat_map(|root| discover_tasks(listing, &root, "editor"))
            .collect();
        out.extend(discover_tasks(listing, &data, "data"));
        let sessions = env
            .var("CLINE_SESSION_DATA_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| data.join("sessions"));
        out.extend(
            listing
                .dirs(&sessions)
                .iter()
                .flat_map(|d| listing.entries(d))
                .filter(|p| p.to_string_lossy().ends_with(".messages.json") && p.is_file())
                .map(|p| StoreFile::file(p, "sdk")),
        );
        out
    }

    fn beside(&self, file: &StoreFile) -> Vec<PathBuf> {
        if file.store == "sdk" {
            if_any(manifest(&file.path)).into_iter().collect()
        } else {
            beside_task(file)
        }
    }

    fn read(&self, file: &StoreFile, _env: &Env, out: &mut dyn Sink) {
        if file.store == "sdk" {
            read_sdk(file, out);
        } else {
            read_task(file, HarnessId::Cln, out);
        }
    }
}

fn name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// A JSON file: `Ok(None)` when missing or malformed (counted), `Err` when unreadable (reported).
fn load(path: &Path, errors: &mut ParseErrors, out: &mut dyn Sink) -> Result<Option<Value>, ()> {
    match fs::read_to_string(path) {
        Ok(text) => match serde_json::from_str(&text) {
            Ok(v) => Ok(Some(v)),
            Err(e) => {
                errors.add(|| format!("{}: {e}", name(path)));
                Ok(None)
            }
        },
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => {
            out.warning(
                AdapterWarning::StoreUnreadable {
                    path: path.to_path_buf(),
                    why: e.to_string(),
                },
                Lost::Unknown,
            );
            Err(())
        }
    }
}

/// The harness a `metadata.importedFrom.tool` names.
fn imported_harness(tool: &str) -> Option<HarnessId> {
    let tool = tool.to_ascii_lowercase();
    if tool.contains("claude") {
        Some(HarnessId::Cla)
    } else if tool.contains("codex") {
        Some(HarnessId::Cdx)
    } else if tool.contains("opencode") {
        Some(HarnessId::Opc)
    } else {
        None
    }
}

/// The `<id>` of a `<id>.messages.json`.
fn sdk_id(messages: &Path) -> String {
    name(messages).trim_end_matches(".messages.json").to_owned()
}

/// The manifest beside a `<id>.messages.json`.
fn manifest(messages: &Path) -> PathBuf {
    messages.with_file_name(format!("{}.json", sdk_id(messages)))
}

/// One SDK session: `<id>.messages.json` and its manifest `<id>.json` beside it.
fn read_sdk(file: &StoreFile, out: &mut dyn Sink) {
    let id = sdk_id(&file.path);
    let manifest_path = manifest(&file.path);
    let mut errors = ParseErrors::default();
    let (Ok(manifest), Ok(messages)) = (
        load(&manifest_path, &mut errors, out),
        load(&file.path, &mut errors, out),
    ) else {
        return errors.report(Lost::Unknown, out);
    };
    let (manifest, Some(messages)) = (manifest.unwrap_or(Value::Null), messages) else {
        return errors.report(Lost::Unknown, out);
    };
    for (what, v) in [("manifest", &manifest), ("messages", &messages)] {
        match v.get("version").and_then(Value::as_i64) {
            Some(1) | None => {}
            Some(n) => {
                return out.warning(
                    AdapterWarning::UnknownSchema {
                        version: format!("cline session {what} v{n}"),
                    },
                    Lost::Unknown,
                )
            }
        }
    }

    let mut t = Transcript::default();
    for m in messages
        .get("messages")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        t.message(m);
    }
    let id = str_at(&manifest, "session_id").map_or(id, str::to_owned);
    let key = |id: &str| SessionKey {
        harness: HarnessId::Cln,
        id: id.to_owned(),
    };
    let parent = id.split_once("__").map(|(root, _)| key(root));
    let meta = manifest.get("metadata").unwrap_or(&Value::Null);
    let imported_from = meta.get("importedFrom").and_then(|i| {
        Some(SessionKey {
            harness: imported_harness(str_at(i, "tool")?)?,
            id: str_at(i, "sourceSessionId")?.to_owned(),
        })
    });
    let project = ["cwd", "workspace_root"]
        .iter()
        .find_map(|k| str_at(&manifest, k).filter(|p| !p.is_empty()))
        .map(PathBuf::from);
    let title = str_at(meta, "title")
        .or_else(|| str_at(&manifest, "prompt"))
        .or_else(|| {
            t.messages
                .iter()
                .find(|m| m.role == Role::User)
                .map(|m| m.text.as_str())
        })
        .and_then(|t| t.lines().find(|l| !l.trim().is_empty()))
        .map(|l| l.trim().to_owned());
    let ts: Vec<DateTime<Utc>> = t.messages.iter().filter_map(|m| m.ts).collect();
    let at = |v: &Value, k: &str| str_at(v, k).and_then(parse_ts);
    let started = at(&manifest, "started_at")
        .or_else(|| ts.iter().min().copied())
        .unwrap_or_else(|| mtime(&file.path));
    let updated = [
        at(&manifest, "ended_at"),
        at(&messages, "updated_at"),
        ts.iter().max().copied(),
    ]
    .into_iter()
    .flatten()
    .fold(started, DateTime::max);
    let mut models = by_use(&t.model_uses);
    if models.is_empty() {
        models.extend(str_at(&manifest, "model").map(str::to_owned));
    }
    out.session(Session {
        key: key(&id),
        synthetic_id: false,
        store: file.store,
        source_path: file.path.clone(),
        project,
        title,
        branch: str_at(&messages, "system_prompt").and_then(git_branch),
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
        imported_from,
        messages: t.messages,
    });
    // The manifest names the session, if it could be read.
    errors.report(Lost::unless(str_at(&manifest, "session_id").is_some()), out);
}

#[derive(Default)]
struct Transcript {
    messages: Vec<Message>,
    model_uses: Vec<String>,
    /// tool_use id → index of the message its result is appended to.
    tools: HashMap<String, usize>,
}

impl Transcript {
    fn push(
        &mut self,
        role: Role,
        ts: Option<DateTime<Utc>>,
        model: Option<&str>,
        text: &str,
        files: Vec<PathBuf>,
    ) -> Option<usize> {
        if text.trim().is_empty() {
            return None;
        }
        self.messages.push(Message {
            idx: self.messages.len() as u32,
            role,
            ts,
            model: model.map(str::to_owned),
            text: text.to_owned(),
            lang: None,
            files,
        });
        Some(self.messages.len() - 1)
    }

    /// One `MessageWithMetadata`: content is a string or blocks.
    fn message(&mut self, m: &Value) {
        let ts = m
            .get("ts")
            .and_then(Value::as_i64)
            .and_then(DateTime::from_timestamp_millis);
        let model = m.get("modelInfo").and_then(|i| str_at(i, "id"));
        let user = str_at(m, "role") == Some("user");
        if !user {
            self.model_uses.extend(model.map(str::to_owned));
        }
        let blocks = match m.get("content") {
            Some(Value::Array(b)) => b.clone(),
            Some(Value::String(s)) => vec![serde_json::json!({"type": "text", "text": s})],
            _ => vec![],
        };
        let mut files = vec![];
        let mut said = String::new();
        for b in &blocks {
            match str_at(b, "type") {
                Some("text") => append(&mut said, str_at(b, "text").unwrap_or("")),
                Some("file") => files.extend(str_at(b, "path").map(PathBuf::from)),
                Some("tool_use") if !user => {
                    self.flush(user, ts, model, &mut said, &mut files);
                    self.tool_use(b, ts, model);
                }
                Some("tool_result") => {
                    let id = str_at(b, "tool_use_id").unwrap_or_default();
                    let result = content_text(b.get("content"));
                    let result = match (result.is_empty(), b.get("content")) {
                        (true, Some(other)) if !other.is_null() && !other.is_array() => {
                            other.to_string()
                        }
                        _ => result,
                    };
                    if let Some(&i) = self.tools.get(id) {
                        append(&mut self.messages[i].text, &result);
                    }
                }
                _ => {} // thinking, images, media
            }
        }
        self.flush(user, ts, model, &mut said, &mut files);
    }

    fn flush(
        &mut self,
        user: bool,
        ts: Option<DateTime<Utc>>,
        model: Option<&str>,
        said: &mut String,
        files: &mut Vec<PathBuf>,
    ) {
        let text = std::mem::take(said);
        if user {
            self.push(
                Role::User,
                ts,
                None,
                &user_words(&text),
                std::mem::take(files),
            );
            return;
        }
        for (role, lang, text) in split_fences(&text) {
            if let Some(i) = self.push(role, ts, model, &text, vec![]) {
                self.messages[i].lang = lang;
            }
        }
    }

    fn tool_use(&mut self, b: &Value, ts: Option<DateTime<Utc>>, model: Option<&str>) {
        let name = str_at(b, "name").unwrap_or("tool");
        let input = b.get("input").unwrap_or(&Value::Null);
        let strings = |k: &str| -> Vec<String> {
            match input.get(k) {
                Some(Value::String(s)) => vec![s.clone()],
                Some(Value::Array(a)) => a
                    .iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect(),
                _ => vec![],
            }
        };
        let (role, text, files) = match name {
            "run_commands" => {
                let mut cmds = strings("commands");
                cmds.extend(strings("command"));
                (Role::Shell, cmds.join("\n"), vec![])
            }
            "apply_patch" => {
                let patch = ["input", "patch"]
                    .iter()
                    .find_map(|k| str_at(input, k))
                    .unwrap_or_default();
                let files = patch
                    .lines()
                    .filter_map(|l| {
                        ["*** Update File: ", "*** Add File: ", "*** Delete File: "]
                            .iter()
                            .find_map(|p| l.strip_prefix(p))
                    })
                    .map(PathBuf::from)
                    .collect();
                (Role::Diff, patch.to_owned(), files)
            }
            "editor" => {
                let path = str_at(input, "path").unwrap_or_default();
                let mut text = path.to_owned();
                if let Value::Object(map) = input {
                    for (k, v) in map {
                        if k != "path" && k != "command" {
                            append(&mut text, v.as_str().unwrap_or_default());
                        }
                    }
                }
                (Role::Diff, text, vec![PathBuf::from(path)])
            }
            _ => {
                let mut paths = strings("file_paths");
                paths.extend(strings("paths"));
                paths.extend(strings("path"));
                let args: Vec<String> = match input {
                    Value::Object(map) => map
                        .values()
                        .flat_map(|v| match v {
                            Value::String(s) => vec![s.clone()],
                            Value::Array(a) => a
                                .iter()
                                .filter_map(|v| v.as_str().map(str::to_owned))
                                .collect(),
                            _ => vec![],
                        })
                        .collect(),
                    _ => vec![],
                };
                let text = format!("{name} {}", args.join(" ")).trim_end().to_owned();
                (
                    Role::Tool,
                    text,
                    paths.into_iter().map(PathBuf::from).collect(),
                )
            }
        };
        if let Some(i) = self.push(role, ts, model, &text, files) {
            if let Some(id) = str_at(b, "id") {
                self.tools.insert(id.to_owned(), i);
            }
        }
    }
}
