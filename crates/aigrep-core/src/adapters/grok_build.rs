//! Grok Build (`grk`): one folder per session at `$GROK_HOME|~/.grok/sessions/<encoded cwd>/<id>/`,
//! with the metadata `summary.json` and the transcript `updates.jsonl` (ACP `session/update`
//! notifications). The folder name of a project is the URL-encoded cwd, or a hashed slug with
//! the real path in a `.cwd` file when the encoded path is too long.
//!
//! The layout is **provisional**: it is documented for the open-source 1.0.45 only, and 2.x is
//! closed source. Session folders that look different are reported as an unknown schema.
//!
//! See `.scratch/aigrep/research/harness-store-grok-build.md`.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde_json::Value;

use super::common::{
    append, mtime, parse_ts, read_jsonl, sorted_dirs, sorted_entries, split_fences, str_at,
    ParseErrors, SUBAGENT_RESUME_OFF,
};
use super::{Adapter, AdapterWarning, Sink, StoreFile};
use crate::model::{
    AdapterInfo, Family, HarnessId, Message, ResumeSpec, Role, Session, SessionKey, SessionKind,
    StoreDesc, Support,
};
use crate::Env;

pub struct GrokBuild;

static INFO: AdapterInfo = AdapterInfo {
    id: HarnessId::Grk,
    name: "Grok Build",
    family: Family::XAi,
    support: Support::Full,
    stores: &[StoreDesc {
        id: "sessions",
        label: "~/.grok/sessions · layout provisional (2.x unverified)",
        priority: 1,
        resume: ResumeSpec::Command {
            template: "grok --resume {id}",
            from_project: false,
        },
    }],
};

const SUMMARY: &str = "summary.json";
const UPDATES: &str = "updates.jsonl";

/// The files and folders of a 1.0.45 session folder.
const KNOWN_FILES: &[&str] = &[
    SUMMARY,
    UPDATES,
    "chat_history.jsonl",
    "system_prompt.txt",
    "prompt_context.json",
    "tool_definitions.json",
    "plan.json",
    "plan_mode.json",
    "signals.json",
    "usage.json",
    "rewind_points.jsonl",
    "feedback.jsonl",
    "announcement_state.json",
    "goal",
    "compaction_checkpoints",
    "subagents",
];

fn root(env: &Env) -> PathBuf {
    env.var("GROK_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| env.home().join(".grok"))
        .join("sessions")
}

impl Adapter for GrokBuild {
    fn info(&self) -> &'static AdapterInfo {
        &INFO
    }

    /// One store file per session: its transcript, or its summary when there is none.
    fn discover(&self, env: &Env) -> Vec<StoreFile> {
        let mut out = vec![];
        for project in sorted_dirs(&root(env)) {
            for session in sorted_dirs(&project) {
                let file = [UPDATES, SUMMARY]
                    .iter()
                    .map(|f| session.join(f))
                    .find(|p| p.is_file());
                out.extend(file.map(|p| StoreFile::file(p, "sessions")));
            }
        }
        out
    }

    fn read(&self, file: &StoreFile, _env: &Env, out: &mut dyn Sink) {
        let dir = file.path.parent().unwrap_or(Path::new(""));
        let unknown: Vec<String> = sorted_entries(dir)
            .iter()
            .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            // `summary.json.lock` and the temp siblings of atomic summary writes.
            .filter(|n| !KNOWN_FILES.contains(&n.as_str()) && !n.starts_with(SUMMARY))
            .filter(|n| !n.starts_with('.'))
            .collect();
        if !unknown.is_empty() {
            out.warning(AdapterWarning::UnknownSchema {
                version: format!("unknown session files: {}", unknown.join(", ")),
            });
        }
        if file.path.file_name().is_some_and(|n| n != UPDATES) {
            out.warning(AdapterWarning::UnknownSchema {
                version: format!("session without {UPDATES}"),
            });
            return;
        }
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
        let summary: Value = fs::read_to_string(dir.join(SUMMARY))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or(Value::Null);
        let info = summary.get("info").unwrap_or(&Value::Null);
        let model = str_at(&summary, "current_model_id").map(str::to_owned);

        let mut log = Updates {
            model: model.clone(),
            ..Updates::default()
        };
        let mut errors = ParseErrors::default();
        read_jsonl(&text, &mut errors, |r| log.update(r));
        log.flush();
        errors.report(out);

        let Some(id) = str_at(info, "id")
            .map(str::to_owned)
            .or_else(|| dir.file_name().map(|n| n.to_string_lossy().into_owned()))
        else {
            return;
        };
        let project = ["source_workspace_dir", "prompt_display_cwd"]
            .iter()
            .find_map(|k| str_at(&summary, k))
            .or_else(|| str_at(info, "cwd"))
            .map(PathBuf::from)
            .or_else(|| dir.parent().and_then(project_of_folder));
        let started = str_at(&summary, "created_at")
            .and_then(parse_ts)
            .or(log.first_ts)
            .unwrap_or_else(|| mtime(&file.path));
        let updated = ["last_active_at", "updated_at"]
            .iter()
            .find_map(|k| str_at(&summary, k).and_then(parse_ts))
            .into_iter()
            .chain(log.last_ts)
            .max()
            .unwrap_or(started)
            .max(started);
        let parent = str_at(&summary, "parent_session_id").map(key);
        let (kind, parent, forked_from) = match str_at(&summary, "session_kind") {
            Some("subagent" | "subagent_fork") => (SessionKind::Subagent, parent, None),
            Some("fork") => (SessionKind::Main, None, parent),
            _ => (SessionKind::Main, None, None),
        };
        out.session(Session {
            key: key(&id),
            synthetic_id: false,
            store: file.store,
            source_path: file.path.clone(),
            project,
            title: ["generated_title", "session_summary"]
                .iter()
                .find_map(|k| str_at(&summary, k))
                .filter(|t| !t.trim().is_empty())
                .map(str::to_owned),
            branch: str_at(&summary, "head_branch").map(str::to_owned),
            models: model.into_iter().collect(),
            started,
            updated,
            kind,
            resume_off: (kind == SessionKind::Subagent).then(|| SUBAGENT_RESUME_OFF.to_owned()),
            parent,
            forked_from,
            imported_from: None,
            messages: log.messages,
        });
    }
}

fn key(id: &str) -> SessionKey {
    SessionKey {
        harness: HarnessId::Grk,
        id: id.to_owned(),
    }
}

/// The project of a `<encoded cwd>` folder: its `.cwd` file, else the URL-decoded name.
fn project_of_folder(folder: &Path) -> Option<PathBuf> {
    if let Ok(cwd) = fs::read_to_string(folder.join(".cwd")) {
        let cwd = cwd.trim();
        if !cwd.is_empty() {
            return Some(PathBuf::from(cwd));
        }
    }
    let name = folder.file_name()?.to_string_lossy();
    name.contains('%')
        .then(|| PathBuf::from(percent_decode(&name)))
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

/// The transcript as read from `updates.jsonl`.
#[derive(Default)]
struct Updates {
    model: Option<String>,
    first_ts: Option<DateTime<Utc>>,
    last_ts: Option<DateTime<Utc>>,
    messages: Vec<Message>,
    /// Tool call id → index of its message.
    calls: HashMap<String, usize>,
    /// Text chunks of the message being received: its kind, text and time.
    pending: Option<(String, String, Option<DateTime<Utc>>)>,
}

impl Updates {
    fn update(&mut self, r: &Value) {
        if str_at(r, "method") != Some("session/update") {
            return; // `_x.ai/session/update` extensions (goals, workflows, …)
        }
        let params = r.get("params").unwrap_or(&Value::Null);
        let ts = params
            .get("_meta")
            .and_then(|m| m.get("agentTimestampMs"))
            .and_then(Value::as_i64)
            .and_then(DateTime::<Utc>::from_timestamp_millis)
            .or_else(|| {
                r.get("timestamp")
                    .and_then(Value::as_i64)
                    .and_then(|s| DateTime::<Utc>::from_timestamp(s, 0))
            });
        if let Some(ts) = ts {
            self.first_ts = Some(self.first_ts.map_or(ts, |f| f.min(ts)));
            self.last_ts = Some(self.last_ts.map_or(ts, |l| l.max(ts)));
        }
        let u = params.get("update").unwrap_or(&Value::Null);
        let kind = str_at(u, "sessionUpdate").unwrap_or_default();
        match kind {
            "user_message_chunk" | "agent_message_chunk" => {
                let content = u.get("content").unwrap_or(&Value::Null);
                let text = match str_at(content, "type") {
                    Some("text") | None => str_at(content, "text").unwrap_or_default(),
                    _ => "", // images, audio, resources
                };
                match &mut self.pending {
                    Some((k, buf, _)) if k == kind => buf.push_str(text),
                    _ => {
                        self.flush();
                        self.pending = Some((kind.to_owned(), text.to_owned(), ts));
                    }
                }
            }
            "agent_thought_chunk" => {} // reasoning; it does not end the message being received
            "tool_call" => {
                self.flush();
                self.tool_call(u, ts);
            }
            "tool_call_update" => {
                self.flush();
                self.tool_update(u, ts);
            }
            _ => self.flush(), // plans, mode and command updates, …
        }
    }

    fn flush(&mut self) {
        let Some((kind, text, ts)) = self.pending.take() else {
            return;
        };
        if kind == "user_message_chunk" {
            if !text.trim().is_empty() {
                self.push(Role::User, ts, text);
            }
            return;
        }
        for (role, lang, part) in split_fences(&text) {
            let idx = self.push(role, ts, part);
            self.messages[idx].lang = lang;
        }
    }

    fn push(&mut self, role: Role, ts: Option<DateTime<Utc>>, text: String) -> usize {
        let idx = self.messages.len();
        self.messages.push(Message {
            idx: idx as u32,
            role,
            ts,
            model: (role != Role::User).then(|| self.model.clone()).flatten(),
            text,
            lang: None,
            files: vec![],
        });
        idx
    }

    fn tool_call(&mut self, u: &Value, ts: Option<DateTime<Utc>>) {
        let input = u.get("rawInput").unwrap_or(&Value::Null);
        let idx = if str_at(u, "kind") == Some("execute") {
            let cmd = str_at(input, "command")
                .or_else(|| str_at(u, "title"))
                .unwrap_or_default();
            self.push(Role::Shell, ts, cmd.to_owned())
        } else {
            let title = str_at(u, "title")
                .or_else(|| str_at(u, "kind"))
                .unwrap_or("tool");
            self.push(Role::Tool, ts, title.to_owned())
        };
        let mut files: Vec<PathBuf> = u
            .get("locations")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|l| str_at(l, "path").map(PathBuf::from))
            .collect();
        files.extend(
            ["path", "file_path"]
                .iter()
                .filter_map(|k| str_at(input, k).map(PathBuf::from)),
        );
        self.add_files(idx, files);
        if let Some(id) = str_at(u, "toolCallId") {
            self.calls.insert(id.to_owned(), idx);
        }
        self.content(idx, u);
    }

    fn tool_update(&mut self, u: &Value, ts: Option<DateTime<Utc>>) {
        let idx = match str_at(u, "toolCallId").and_then(|id| self.calls.get(id)) {
            Some(&idx) => idx,
            None => {
                let idx = self.push(
                    Role::Tool,
                    ts,
                    str_at(u, "title").unwrap_or("tool").to_owned(),
                );
                if let Some(id) = str_at(u, "toolCallId") {
                    self.calls.insert(id.to_owned(), idx);
                }
                idx
            }
        };
        self.content(idx, u);
        if let Some(code) = u
            .get("rawOutput")
            .and_then(|o| o.get("exit_code"))
            .and_then(Value::as_i64)
            .filter(|c| *c != 0)
        {
            append(&mut self.messages[idx].text, &format!("[exit {code}]"));
        }
    }

    /// Adds a tool call's `content[]`: text output, or diffs (which make it a Diff message).
    fn content(&mut self, idx: usize, u: &Value) {
        let items = u
            .get("content")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for item in &items {
            match str_at(item, "type") {
                Some("diff") => {
                    let path = str_at(item, "path").unwrap_or_default();
                    let msg = &mut self.messages[idx];
                    if msg.role != Role::Diff {
                        msg.role = Role::Diff;
                        msg.text.clear();
                    }
                    append(&mut msg.text, path);
                    append(&mut msg.text, &diff_text(item));
                    self.add_files(idx, [PathBuf::from(path)]);
                }
                Some("content") => {
                    let text = item
                        .get("content")
                        .and_then(|c| str_at(c, "text"))
                        .unwrap_or_default();
                    append(&mut self.messages[idx].text, text);
                }
                _ => {} // terminals and other embedded content
            }
        }
    }

    fn add_files(&mut self, idx: usize, files: impl IntoIterator<Item = PathBuf>) {
        let have = &mut self.messages[idx].files;
        for f in files {
            if !f.as_os_str().is_empty() && !have.contains(&f) {
                have.push(f);
            }
        }
    }
}

/// The old text as `-` lines and the new text as `+` lines.
fn diff_text(item: &Value) -> String {
    let old = str_at(item, "oldText").unwrap_or_default();
    let new = str_at(item, "newText").unwrap_or_default();
    old.lines()
        .map(|l| format!("-{l}"))
        .chain(new.lines().map(|l| format!("+{l}")))
        .collect::<Vec<_>>()
        .join("\n")
}
