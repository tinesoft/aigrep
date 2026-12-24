//! Codex CLI (`cdx`): JSONL "rollout" files under `$CODEX_HOME|~/.codex/`, in `sessions/YYYY/MM/DD/`
//! and the flat `archived_sessions/`, plain or zstd-compressed (`.jsonl.zst`).
//!
//! See `.scratch/aigrep/research/harness-store-codex.md` for the store layout and record shapes.
//! `response_item` lines carry prose and tool calls in both history modes; `event_msg` lines only
//! add what they lack (patch file lists, command output), merged by call id.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde_json::Value;

use super::common::{
    append, between, by_use, mtime, parse_ts, split_fences, str_at, ParseErrors,
    SUBAGENT_RESUME_OFF,
};
use super::{Adapter, AdapterWarning, Listing, Lost, Sink, StoreFile};
use crate::model::{
    AdapterInfo, Family, HarnessId, Message, ResumeSpec, Role, Session, SessionKey, SessionKind,
    StoreDesc, Support,
};
use crate::Env;

pub struct Codex;

const RESUME: ResumeSpec = ResumeSpec::Command {
    template: "codex resume {id}",
    from_project: true,
};

static INFO: AdapterInfo = AdapterInfo {
    id: HarnessId::Cdx,
    name: "Codex CLI",
    family: Family::OpenAi,
    support: Support::Full,
    stores: &[
        StoreDesc {
            id: "sessions",
            label: "~/.codex/sessions",
            priority: 2,
            resume: RESUME,
        },
        StoreDesc {
            id: "archived",
            label: "~/.codex/archived_sessions",
            priority: 1,
            resume: RESUME,
        },
    ],
};

/// User "messages" that are context Codex injects, not prompts.
const INJECTED: &[&str] = &[
    "<environment_context>",
    "<user_instructions>",
    "# AGENTS.md instructions for",
    "<turn_aborted>",
    "<subagent_notification>",
];

const ZST: &str = ".zst";

fn root(env: &Env) -> PathBuf {
    env.var("CODEX_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| env.home().join(".codex"))
}

fn is_rollout(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    name.starts_with("rollout-")
        && (name.ends_with(".jsonl") || name.ends_with(".jsonl.zst"))
        && path.is_file()
}

/// Every rollout under `dir`, depth first, in name order.
fn walk(listing: &Listing, dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in listing.entries(dir) {
        if entry.is_dir() {
            walk(listing, &entry, out);
        } else if is_rollout(&entry) {
            out.push(entry);
        }
    }
}

impl Adapter for Codex {
    fn info(&self) -> &'static AdapterInfo {
        &INFO
    }

    fn discover(&self, env: &Env, listing: &Listing) -> Vec<StoreFile> {
        let root = root(env);
        let mut live = vec![];
        walk(listing, &root.join("sessions"), &mut live);
        let archived = listing
            .entries(&root.join("archived_sessions"))
            .into_iter()
            .filter(|p| is_rollout(p));
        live.into_iter()
            .map(|p| StoreFile::file(p, "sessions"))
            .chain(archived.map(|p| StoreFile::file(p, "archived")))
            .collect()
    }

    fn read(&self, file: &StoreFile, env: &Env, out: &mut dyn Sink) {
        let (path, text) = match load(&file.path) {
            Ok(loaded) => loaded,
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
        let mut rollout = Rollout::default();
        let mut errors = ParseErrors::default();
        rollout.parse(&text, &mut errors);
        // Without its meta record, the id is a guess from the file's name.
        let meta_id = rollout.meta.as_ref().and_then(|m| str_at(m, "id"));
        errors.report(Lost::unless(meta_id.is_some()), out);
        match &rollout.meta {
            None => out.warning(
                AdapterWarning::UnknownSchema {
                    version: "rollout without session_meta".into(),
                },
                Lost::Unknown,
            ),
            Some(meta) => match str_at(meta, "history_mode") {
                None | Some("legacy" | "paginated") => {}
                Some(mode) => out.warning(
                    AdapterWarning::UnknownSchema {
                        version: format!("history_mode {mode}"),
                    },
                    Lost::unless(meta_id.is_some()),
                ),
            },
        }
        let meta = rollout.meta.take().unwrap_or(Value::Null);
        let Some(id) = str_at(&meta, "id")
            .map(str::to_owned)
            .or_else(|| id_from_name(&path))
        else {
            return;
        };
        let parent = str_at(&meta, "parent_thread_id").map(key);
        let fallback = mtime(&path);
        let started = str_at(&meta, "timestamp")
            .and_then(parse_ts)
            .or(rollout.first_ts)
            .unwrap_or(fallback);
        out.session(Session {
            key: key(&id),
            synthetic_id: false,
            store: file.store,
            source_path: path,
            project: str_at(&meta, "cwd").map(PathBuf::from),
            title: thread_name(&root(env), &id),
            branch: meta
                .get("git")
                .and_then(|g| str_at(g, "branch"))
                .map(str::to_owned),
            models: by_use(&rollout.model_uses),
            started,
            updated: rollout.last_ts.unwrap_or(started).max(started),
            kind: if parent.is_some() {
                SessionKind::Subagent
            } else {
                SessionKind::Main
            },
            resume_off: parent.as_ref().map(|_| SUBAGENT_RESUME_OFF.to_owned()),
            parent,
            forked_from: str_at(&meta, "forked_from_id").map(key),
            imported_from: None,
            messages: rollout.messages,
        });
    }
}

fn key(id: &str) -> SessionKey {
    SessionKey {
        harness: HarnessId::Cdx,
        id: id.to_owned(),
    }
}

/// Reads a rollout, decompressing `.zst`. Codex compresses or decompresses a rollout by atomic
/// rename, so a file listed under one name may be found under the other.
fn load(path: &Path) -> io::Result<(PathBuf, String)> {
    let read = |p: &Path| -> io::Result<String> {
        let bytes = fs::read(p)?;
        let bytes = if p.to_string_lossy().ends_with(ZST) {
            zstd::decode_all(&bytes[..])?
        } else {
            bytes
        };
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    };
    match read(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let name = path.to_string_lossy();
            let other = match name.strip_suffix(ZST) {
                Some(plain) => PathBuf::from(plain),
                None => PathBuf::from(format!("{name}{ZST}")),
            };
            read(&other).map(|t| (other, t)).map_err(|_| e)
        }
        r => r.map(|t| (path.to_path_buf(), t)),
    }
}

/// `rollout-<ts>-<uuid>[_<rolloutId>].jsonl[.zst]` → `<uuid>`.
fn id_from_name(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_string_lossy();
    let stem = name.strip_suffix(ZST).unwrap_or(&name);
    let stem = stem.strip_suffix(".jsonl")?;
    let stem = stem.split('_').next()?;
    (stem.len() >= 36).then(|| stem[stem.len() - 36..].to_owned())
}

/// The latest user-assigned name of a thread, from `session_index.jsonl`.
fn thread_name(root: &Path, id: &str) -> Option<String> {
    let text = fs::read_to_string(root.join("session_index.jsonl")).ok()?;
    text.lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(|v| str_at(v, "id") == Some(id))
        .filter_map(|v| str_at(&v, "thread_name").map(str::to_owned))
        .next_back()
}

#[derive(Default)]
struct Rollout {
    meta: Option<Value>,
    messages: Vec<Message>,
    first_ts: Option<DateTime<Utc>>,
    last_ts: Option<DateTime<Utc>>,
    /// The model of the current turn, from `turn_context`.
    model: Option<String>,
    model_uses: Vec<String>,
    /// Call id → index of the message its output and file list attach to.
    calls: HashMap<String, usize>,
    /// Messages that already have their output.
    has_output: Vec<bool>,
}

impl Rollout {
    fn parse(&mut self, text: &str, errors: &mut ParseErrors) {
        let complete = text.ends_with('\n');
        let lines: Vec<&str> = text.lines().collect();
        for (n, line) in lines.iter().enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            match serde_json::from_str::<Value>(line) {
                Ok(record) if record.is_object() => self.record(&record),
                // A live session may be mid-way through appending its last line.
                Err(_) if !complete && n + 1 == lines.len() => {}
                Ok(_) => errors.add(|| format!("line {}: not a record", n + 1)),
                Err(e) => errors.add(|| format!("line {}: {e}", n + 1)),
            }
        }
    }

    fn record(&mut self, r: &Value) {
        let ts = str_at(r, "timestamp").and_then(parse_ts);
        if let Some(ts) = ts {
            self.first_ts = Some(self.first_ts.map_or(ts, |f| f.min(ts)));
            self.last_ts = Some(self.last_ts.map_or(ts, |l| l.max(ts)));
        }
        let payload = r.get("payload").unwrap_or(&Value::Null);
        match str_at(r, "type") {
            Some("session_meta") if self.meta.is_none() => self.meta = Some(payload.clone()),
            Some("turn_context") => {
                if let Some(m) = str_at(payload, "model") {
                    self.model = Some(m.to_owned());
                    self.model_uses.push(m.to_owned());
                }
            }
            Some("response_item") => self.response_item(payload, ts),
            Some("event_msg") => self.event(payload, ts),
            _ => {} // the record kinds grow often; unknown ones are ignored
        }
    }

    fn push(&mut self, role: Role, ts: Option<DateTime<Utc>>, text: String) -> usize {
        let idx = self.messages.len();
        let model = (role != Role::User).then(|| self.model.clone()).flatten();
        self.messages.push(Message {
            idx: idx as u32,
            role,
            ts,
            model,
            text,
            lang: None,
            files: vec![],
        });
        self.has_output.push(false);
        idx
    }

    fn call(&mut self, p: &Value, idx: usize) {
        if let Some(id) = str_at(p, "call_id") {
            self.calls.insert(id.to_owned(), idx);
        }
    }

    fn response_item(&mut self, p: &Value, ts: Option<DateTime<Utc>>) {
        match str_at(p, "type") {
            Some("message") => {
                let text = content_text(p.get("content"));
                match str_at(p, "role") {
                    Some("user") => self.user(&text, ts),
                    Some("assistant") => {
                        for (role, lang, text) in split_fences(&text) {
                            let idx = self.push(role, ts, text);
                            self.messages[idx].lang = lang;
                        }
                    }
                    _ => {} // developer instructions
                }
            }
            Some("function_call") => {
                let name = str_at(p, "name").unwrap_or("tool");
                let args = str_at(p, "arguments")
                    .and_then(|a| serde_json::from_str::<Value>(a).ok())
                    .unwrap_or(Value::Null);
                let idx = match name {
                    "shell" | "container.exec" => {
                        let cmd = command_text(args.get("command"));
                        self.push(Role::Shell, ts, cmd)
                    }
                    "shell_command" | "exec_command" | "write_stdin" => {
                        let cmd = ["command", "cmd", "chars"]
                            .iter()
                            .find_map(|k| str_at(&args, k))
                            .unwrap_or_default();
                        self.push(Role::Shell, ts, cmd.to_owned())
                    }
                    "apply_patch" => {
                        let patch = ["input", "patch"]
                            .iter()
                            .find_map(|k| str_at(&args, k))
                            .unwrap_or_default();
                        self.patch(patch, ts)
                    }
                    _ => self.push(Role::Tool, ts, tool_text(name, &args)),
                };
                self.call(p, idx);
            }
            Some("custom_tool_call") => {
                let name = str_at(p, "name").unwrap_or("tool");
                let input = str_at(p, "input").unwrap_or_default();
                let idx = if name == "apply_patch" {
                    self.patch(input, ts)
                } else {
                    self.push(Role::Tool, ts, format!("{name} {input}").trim().to_owned())
                };
                self.call(p, idx);
            }
            Some("local_shell_call") => {
                let cmd = command_text(p.get("action").and_then(|a| a.get("command")));
                let idx = self.push(Role::Shell, ts, cmd);
                self.call(p, idx);
            }
            Some("web_search_call") => {
                let query = p
                    .get("action")
                    .and_then(|a| str_at(a, "query"))
                    .unwrap_or_default();
                self.push(
                    Role::Tool,
                    ts,
                    format!("web_search {query}").trim().to_owned(),
                );
            }
            Some("function_call_output" | "custom_tool_call_output") => {
                let output = output_text(p.get("output"));
                if let Some(&idx) = str_at(p, "call_id").and_then(|id| self.calls.get(id)) {
                    self.output(idx, &output);
                }
            }
            _ => {} // reasoning (mostly encrypted), compaction, …
        }
    }

    fn user(&mut self, text: &str, ts: Option<DateTime<Utc>>) {
        let trimmed = text.trim_start();
        if trimmed.is_empty() || INJECTED.iter().any(|i| trimmed.starts_with(i)) {
            return;
        }
        if let Some(inner) = between(trimmed, "<user_shell_command>", "</user_shell_command>") {
            let cmd = between(inner, "<command>", "</command>")
                .unwrap_or(inner)
                .trim();
            let idx = self.push(Role::Shell, ts, cmd.to_owned());
            if let Some(result) = between(inner, "<result>", "</result>") {
                self.output(idx, result.trim());
            }
            return;
        }
        self.push(Role::User, ts, text.to_owned());
    }

    /// An `apply_patch` call: the patch text, and the files its headers name.
    fn patch(&mut self, patch: &str, ts: Option<DateTime<Utc>>) -> usize {
        let idx = self.push(Role::Diff, ts, patch.to_owned());
        let files: Vec<PathBuf> = patch
            .lines()
            .filter_map(|l| {
                ["*** Add File: ", "*** Update File: ", "*** Delete File: "]
                    .iter()
                    .find_map(|h| l.strip_prefix(h))
            })
            .map(|f| self.abs(f.trim()))
            .collect();
        self.add_files(idx, files);
        // A patch's output only says which files it touched.
        self.has_output[idx] = true;
        idx
    }

    fn abs(&self, path: &str) -> PathBuf {
        let path = PathBuf::from(path);
        match self.meta.as_ref().and_then(|m| str_at(m, "cwd")) {
            Some(cwd) if path.is_relative() => Path::new(cwd).join(path),
            _ => path,
        }
    }

    fn add_files(&mut self, idx: usize, files: impl IntoIterator<Item = PathBuf>) {
        let have = &mut self.messages[idx].files;
        for f in files {
            if !have.contains(&f) {
                have.push(f);
            }
        }
    }

    fn output(&mut self, idx: usize, output: &str) {
        if !self.has_output[idx] {
            append(&mut self.messages[idx].text, output);
            self.has_output[idx] = true;
        }
    }

    fn event(&mut self, p: &Value, ts: Option<DateTime<Utc>>) {
        match str_at(p, "type") {
            Some("patch_apply_end") => {
                let files = change_paths(p.get("changes"));
                match str_at(p, "call_id")
                    .and_then(|id| self.calls.get(id))
                    .copied()
                {
                    Some(idx) => self.add_files(idx, files),
                    None => {
                        let idx = self.push(Role::Diff, ts, changes_text(p.get("changes")));
                        self.add_files(idx, files);
                    }
                }
            }
            Some("item_completed") => {
                let item = p.get("item").unwrap_or(&Value::Null);
                let known = str_at(item, "id")
                    .and_then(|id| self.calls.get(id))
                    .copied();
                match str_at(item, "type") {
                    Some("CommandExecution") => {
                        let output = str_at(item, "aggregated_output").unwrap_or_default();
                        let idx = known.unwrap_or_else(|| {
                            let cmd = command_text(item.get("command"));
                            self.push(Role::Shell, ts, cmd)
                        });
                        self.output(idx, output);
                    }
                    Some("FileChange") => {
                        let files = change_paths(item.get("changes"));
                        let idx = known.unwrap_or_else(|| {
                            self.push(Role::Diff, ts, changes_text(item.get("changes")))
                        });
                        self.add_files(idx, files);
                    }
                    _ => {} // user and agent messages also come as response items
                }
            }
            _ => {} // user_message / agent_message duplicate the response items
        }
    }
}

/// The text of a message's `input_text` / `output_text` items.
fn content_text(content: Option<&Value>) -> String {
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

/// A tool output: a string, or content items.
fn output_text(output: Option<&Value>) -> String {
    match output {
        Some(Value::Object(o)) => output_text(o.get("content")),
        other => content_text(other),
    }
}

/// `["bash", "-lc", "cargo test"]` → `cargo test`; other argv are joined by spaces.
fn command_text(cmd: Option<&Value>) -> String {
    match cmd {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(argv)) => {
            let argv: Vec<&str> = argv.iter().filter_map(Value::as_str).collect();
            match argv.as_slice() {
                [sh, flag, script] if sh.ends_with("sh") && flag.starts_with('-') => {
                    (*script).to_owned()
                }
                _ => argv.join(" "),
            }
        }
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

fn change_paths(changes: Option<&Value>) -> Vec<PathBuf> {
    match changes {
        Some(Value::Object(map)) => map.keys().map(PathBuf::from).collect(),
        _ => vec![],
    }
}

/// Each changed path followed by its diff (or new content).
fn changes_text(changes: Option<&Value>) -> String {
    let Some(Value::Object(map)) = changes else {
        return String::new();
    };
    let mut text = String::new();
    for (path, change) in map {
        append(&mut text, path);
        let body = ["unified_diff", "content"]
            .iter()
            .find_map(|k| str_at(change, k))
            .unwrap_or_default();
        append(&mut text, body);
    }
    text
}
