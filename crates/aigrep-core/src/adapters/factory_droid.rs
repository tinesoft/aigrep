//! Factory Droid (`fdr`): one JSONL transcript per session under
//! `$FACTORY_HOME|~/.factory/sessions/<dashed-cwd>/<uuid>.jsonl`, plus a `<uuid>.settings.json`
//! sidecar that holds the model. Sessions from before CLI 0.26.7 may sit flat in `sessions/`.
//!
//! See `.scratch/aigrep/research/harness-store-factory-droid.md`. Factory publishes no schema:
//! the record shapes come from third-party parsers, hence `experimental`. Lines are a
//! `session_start` header, then `message` records holding Anthropic-style content blocks.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde_json::Value;

use super::common::{
    append, mtime, parse_ts, sorted_dirs, sorted_entries, split_fences, str_at, ParseErrors,
};
use super::{Adapter, AdapterWarning, Sink, StoreFile};
use crate::model::{
    AdapterInfo, Family, HarnessId, Message, ResumeSpec, Role, Session, SessionKey, SessionKind,
    StoreDesc, Support,
};
use crate::Env;

pub struct FactoryDroid;

static INFO: AdapterInfo = AdapterInfo {
    id: HarnessId::Fdr,
    name: "Factory Droid",
    family: Family::Oss,
    support: Support::Experimental,
    stores: &[StoreDesc {
        id: "sessions",
        label: "~/.factory/sessions",
        priority: 1,
        // Droid refuses a session id saved in another folder (CLI 1.21).
        resume: ResumeSpec::Command {
            template: "droid --resume {id}",
            from_project: true,
        },
    }],
};

const SHELL_TOOLS: &[&str] = &["Execute", "Bash", "Shell"];
const EDIT_TOOLS: &[&str] = &["Edit", "MultiEdit", "Create", "Write", "ApplyPatch"];

fn sessions_dir(env: &Env) -> PathBuf {
    env.var("FACTORY_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| env.home().join(".factory"))
        .join("sessions")
}

fn is_transcript(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == "jsonl") && path.is_file()
}

impl Adapter for FactoryDroid {
    fn info(&self) -> &'static AdapterInfo {
        &INFO
    }

    fn discover(&self, env: &Env) -> Vec<StoreFile> {
        let root = sessions_dir(env);
        let per_project = sorted_dirs(&root)
            .into_iter()
            .flat_map(|dir| sorted_entries(&dir));
        let flat = sorted_entries(&root);
        per_project
            .chain(flat)
            .filter(|p| is_transcript(p))
            .map(|p| StoreFile::file(p, "sessions"))
            .collect()
    }

    fn read(&self, file: &StoreFile, env: &Env, out: &mut dyn Sink) {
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
        let name = file.path.file_name().unwrap_or_default().to_string_lossy();
        let mut t = Transcript::default();
        let mut errors = ParseErrors::default();
        t.parse(&text, &name, &mut errors);
        errors.report(out);
        if t.header.is_none() && !t.any_message {
            out.warning(AdapterWarning::UnknownSchema {
                version: format!("{name}: no session_start and no message"),
            });
            return;
        }
        let header = t.header.take().unwrap_or(Value::Null);
        let stem = file.path.file_stem().unwrap_or_default().to_string_lossy();
        let id = str_at(&header, "id").unwrap_or(&stem).to_owned();
        let project = str_at(&header, "cwd")
            .filter(|c| !c.is_empty())
            .map(PathBuf::from)
            .or_else(|| project_from_folder(&file.path, &sessions_dir(env)));
        let model = sidecar_model(&file.path);
        if let Some(m) = &model {
            for msg in t.messages.iter_mut().filter(|m| m.role != Role::User) {
                msg.model = Some(m.clone());
            }
        }
        let started = t.first_ts.unwrap_or_else(|| mtime(&file.path));
        out.session(Session {
            key: SessionKey {
                harness: HarnessId::Fdr,
                id,
            },
            synthetic_id: false,
            store: file.store,
            source_path: file.path.clone(),
            project,
            title: ["title", "sessionTitle"]
                .iter()
                .find_map(|k| str_at(&header, k))
                .map(str::to_owned),
            branch: None,
            models: model.into_iter().collect(),
            started,
            updated: t.last_ts.unwrap_or(started).max(started),
            kind: SessionKind::Main,
            parent: None,
            forked_from: None,
            imported_from: None,
            resume_off: None,
            messages: t.messages,
        });
    }
}

/// `sessions/-home-u-app/<id>.jsonl` → `/home/u/app`. Lossy (a dash in a folder name is
/// ambiguous), so only used when the header has no `cwd`. Flat legacy files have no project.
fn project_from_folder(path: &Path, root: &Path) -> Option<PathBuf> {
    let dir = path.parent()?;
    if dir == root {
        return None;
    }
    let name = dir.file_name()?.to_string_lossy();
    name.starts_with('-')
        .then(|| PathBuf::from(name.replace('-', "/")))
}

/// The `model` of the `<id>.settings.json` sidecar next to a transcript.
fn sidecar_model(transcript: &Path) -> Option<String> {
    let stem = transcript.file_stem()?.to_string_lossy();
    let sidecar = transcript.with_file_name(format!("{stem}.settings.json"));
    let v: Value = serde_json::from_slice(&fs::read(sidecar).ok()?).ok()?;
    str_at(&v, "model").map(str::to_owned)
}

#[derive(Default)]
struct Transcript {
    header: Option<Value>,
    any_message: bool,
    messages: Vec<Message>,
    first_ts: Option<DateTime<Utc>>,
    last_ts: Option<DateTime<Utc>>,
    /// Tool use id → the message its result attaches to (None: a result is not shown).
    calls: HashMap<String, Option<usize>>,
}

impl Transcript {
    fn parse(&mut self, text: &str, name: &str, errors: &mut ParseErrors) {
        let complete = text.ends_with('\n');
        // Split on `\n` only: saved history may hold other line separators (CLI 0.232).
        let lines: Vec<&str> = text.split('\n').collect();
        for (n, line) in lines.iter().enumerate() {
            let line = line.trim_end_matches('\r');
            if line.trim().is_empty() {
                continue;
            }
            match serde_json::from_str::<Value>(line) {
                Ok(record) if record.is_object() => self.record(&record),
                // A live session may be mid-way through appending its last line.
                Err(_) if !complete && n + 1 == lines.len() => {}
                Ok(_) => errors.add(|| format!("{name} line {}: not a record", n + 1)),
                Err(e) => errors.add(|| format!("{name} line {}: {e}", n + 1)),
            }
        }
    }

    fn record(&mut self, r: &Value) {
        match str_at(r, "type") {
            Some("session_start") if self.header.is_none() => self.header = Some(r.clone()),
            Some("message") => {
                self.any_message = true;
                let ts = str_at(r, "timestamp").and_then(parse_ts);
                if let Some(ts) = ts {
                    self.first_ts = Some(self.first_ts.map_or(ts, |f| f.min(ts)));
                    self.last_ts = Some(self.last_ts.map_or(ts, |l| l.max(ts)));
                }
                let msg = r.get("message").unwrap_or(&Value::Null);
                // Injected system reminders and context.
                if str_at(msg, "visibility") == Some("hidden")
                    || str_at(r, "visibility") == Some("hidden")
                {
                    return;
                }
                self.message(msg, ts);
            }
            _ => {} // todo_state, compaction_state and fields added later
        }
    }

    fn push(&mut self, role: Role, ts: Option<DateTime<Utc>>, text: String) -> usize {
        let idx = self.messages.len();
        self.messages.push(Message {
            idx: idx as u32,
            role,
            ts,
            model: None,
            text,
            lang: None,
            files: vec![],
        });
        idx
    }

    fn message(&mut self, msg: &Value, ts: Option<DateTime<Utc>>) {
        let user = str_at(msg, "role") == Some("user");
        let blocks = match msg.get("content") {
            Some(Value::String(s)) => vec![serde_json::json!({"type": "text", "text": s})],
            Some(Value::Array(blocks)) => blocks.clone(),
            _ => vec![],
        };
        for b in &blocks {
            match str_at(b, "type") {
                Some("text") => {
                    let text = str_at(b, "text").unwrap_or_default();
                    if text.trim().is_empty() {
                        continue;
                    }
                    if user {
                        self.push(Role::User, ts, text.to_owned());
                    } else {
                        for (role, lang, text) in split_fences(text) {
                            let idx = self.push(role, ts, text);
                            self.messages[idx].lang = lang;
                        }
                    }
                }
                Some("tool_use") => self.tool_use(b, ts),
                Some("tool_result") => {
                    let Some(Some(idx)) =
                        str_at(b, "tool_use_id").and_then(|id| self.calls.remove(id))
                    else {
                        continue;
                    };
                    append(&mut self.messages[idx].text, &block_text(b.get("content")));
                }
                _ => {} // thinking, images
            }
        }
    }

    fn tool_use(&mut self, b: &Value, ts: Option<DateTime<Utc>>) {
        let name = str_at(b, "name").unwrap_or("tool");
        let input = b.get("input").unwrap_or(&Value::Null);
        let (idx, shows_result) = if SHELL_TOOLS.contains(&name) {
            let cmd = str_at(input, "command").unwrap_or_default().to_owned();
            (self.push(Role::Shell, ts, cmd), true)
        } else if EDIT_TOOLS.contains(&name) {
            (self.edit(name, input, ts), false)
        } else {
            (self.push(Role::Tool, ts, tool_text(name, input)), true)
        };
        if let Some(id) = str_at(b, "id") {
            self.calls
                .insert(id.to_owned(), shows_result.then_some(idx));
        }
    }

    /// An edit tool: the file, then `-`/`+` lines made from its arguments, or the patch.
    fn edit(&mut self, name: &str, input: &Value, ts: Option<DateTime<Utc>>) -> usize {
        if name == "ApplyPatch" {
            let patch = ["input", "patch"]
                .iter()
                .find_map(|k| str_at(input, k))
                .unwrap_or_default();
            let files = patch
                .lines()
                .filter_map(|l| {
                    ["*** Add File: ", "*** Update File: ", "*** Delete File: "]
                        .iter()
                        .find_map(|h| l.strip_prefix(h))
                })
                .map(|f| self.abs(f.trim()))
                .collect();
            let idx = self.push(Role::Diff, ts, patch.to_owned());
            self.messages[idx].files = files;
            return idx;
        }
        let path = ["file_path", "filepath", "path"]
            .iter()
            .find_map(|k| str_at(input, k))
            .unwrap_or_default();
        let mut text = path.to_owned();
        let mut pair = |e: &Value| {
            let old = ["old_str", "old_string"].iter().find_map(|k| str_at(e, k));
            let new = ["new_str", "new_string", "content", "contents"]
                .iter()
                .find_map(|k| str_at(e, k));
            for (sign, body) in [("-", old), ("+", new)] {
                for line in body.unwrap_or_default().lines() {
                    append(&mut text, &format!("{sign}{line}"));
                }
            }
        };
        match input.get("edits") {
            Some(Value::Array(edits)) => edits.iter().for_each(&mut pair),
            _ => pair(input),
        }
        let idx = self.push(Role::Diff, ts, text);
        if !path.is_empty() {
            self.messages[idx].files = vec![self.abs(path)];
        }
        idx
    }

    fn abs(&self, path: &str) -> PathBuf {
        let path = PathBuf::from(path);
        match self.header.as_ref().and_then(|h| str_at(h, "cwd")) {
            Some(cwd) if path.is_relative() => Path::new(cwd).join(path),
            _ => path,
        }
    }
}

/// A tool result's content: a string or text blocks.
fn block_text(content: Option<&Value>) -> String {
    match content {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|i| str_at(i, "text"))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

/// `name` followed by the tool's string arguments.
fn tool_text(name: &str, input: &Value) -> String {
    let values: Vec<&str> = match input {
        Value::Object(map) => map.values().filter_map(Value::as_str).collect(),
        _ => vec![],
    };
    format!("{name} {}", values.join(" ")).trim_end().to_owned()
}
