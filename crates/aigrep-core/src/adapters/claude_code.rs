//! Claude Code (`cla`): JSONL transcripts under `$CLAUDE_CONFIG_DIR|~/.claude/projects/`.
//!
//! See `.scratch/aigrep/research/harness-store-claude-code.md` for the store layout and the
//! record shapes this reads.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde_json::Value;

use super::{Adapter, AdapterWarning, Sink, StoreFile};
use crate::model::{
    AdapterInfo, Family, HarnessId, Message, ResumeSpec, Role, Session, SessionKey, SessionKind,
    StoreDesc, Support,
};
use crate::Env;

pub struct ClaudeCode;

static INFO: AdapterInfo = AdapterInfo {
    id: HarnessId::Cla,
    name: "Claude Code",
    family: Family::Anthropic,
    support: Support::Full,
    stores: &[StoreDesc {
        id: "cli",
        label: "~/.claude/projects",
        priority: 1,
        resume: ResumeSpec::Command {
            template: "claude --resume {id}",
            from_project: true,
        },
    }],
};

const SUBAGENT_RESUME_OFF: &str = "subagent · resume the parent session";

impl Adapter for ClaudeCode {
    fn info(&self) -> &'static AdapterInfo {
        &INFO
    }

    fn discover(&self, env: &Env) -> Vec<StoreFile> {
        let config = env
            .var("CLAUDE_CONFIG_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| env.home().join(".claude"));
        let mut files = vec![];
        for project in sorted_dirs(&config.join("projects")) {
            for entry in sorted_entries(&project) {
                if entry.is_dir() {
                    files.extend(
                        sorted_entries(&entry.join("subagents"))
                            .into_iter()
                            .filter(|p| is_transcript(p)),
                    );
                } else if is_transcript(&entry) {
                    files.push(entry);
                }
            }
        }
        files
            .into_iter()
            .map(|path| StoreFile { path, store: "cli" })
            .collect()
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
        let mut transcript = Transcript::default();
        let mut errors = ParseErrors::default();
        transcript.parse(&text, &mut errors);
        if errors.count > 0 {
            out.warning(AdapterWarning::ParseErrors {
                count: errors.count,
                first: errors.first,
            });
        }
        if transcript.messages.is_empty() && transcript.first_cwd.is_none() {
            return;
        }

        let stem = file
            .path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let parent_file = subagent_parent(&file.path);
        let (kind, parent, project, resume_off) = match &parent_file {
            Some(parent_path) => {
                let parent_id = parent_path
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                let project = first_cwd(parent_path).or_else(|| transcript.first_cwd.clone());
                (
                    SessionKind::Subagent,
                    Some(SessionKey {
                        harness: HarnessId::Cla,
                        id: parent_id,
                    }),
                    project,
                    Some(SUBAGENT_RESUME_OFF.to_string()),
                )
            }
            None => (SessionKind::Main, None, transcript.first_cwd.clone(), None),
        };
        let fallback = fs::metadata(&file.path)
            .and_then(|m| m.modified())
            .map(DateTime::<Utc>::from)
            .unwrap_or_default();
        out.session(Session {
            key: SessionKey {
                harness: HarnessId::Cla,
                id: stem,
            },
            synthetic_id: false,
            store: file.store,
            source_path: file.path.clone(),
            project: project.map(PathBuf::from),
            title: transcript.title.clone(),
            branch: transcript.branch.clone(),
            models: transcript.models(),
            started: transcript.first_ts.unwrap_or(fallback),
            updated: transcript.last_ts.unwrap_or(fallback),
            kind,
            parent,
            forked_from: None,
            imported_from: None,
            resume_off,
            messages: transcript.messages,
        });
    }
}

fn sorted_entries(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = fs::read_dir(dir)
        .map(|rd| rd.filter_map(|e| e.ok().map(|e| e.path())).collect())
        .unwrap_or_default();
    out.sort();
    out
}

fn sorted_dirs(dir: &Path) -> Vec<PathBuf> {
    sorted_entries(dir)
        .into_iter()
        .filter(|p| p.is_dir())
        .collect()
}

/// `*.jsonl`, minus the `.orphaned-` and `.superseded-` copies Claude Code sets aside.
fn is_transcript(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    path.is_file()
        && name.ends_with(".jsonl")
        && !name.contains(".orphaned-")
        && !name.contains(".superseded-")
}

/// `projects/<p>/<parent>/subagents/agent-x.jsonl` → `projects/<p>/<parent>.jsonl`.
fn subagent_parent(path: &Path) -> Option<PathBuf> {
    let subagents = path.parent()?;
    if subagents.file_name()? != "subagents" {
        return None;
    }
    let parent_dir = subagents.parent()?;
    let mut name = parent_dir.file_name()?.to_os_string();
    name.push(".jsonl");
    Some(parent_dir.with_file_name(name))
}

/// The first `cwd` of a transcript's user or assistant lines.
fn first_cwd(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    text.lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .find(|v| {
            matches!(str_at(v, "type"), Some("user" | "assistant")) && str_at(v, "cwd").is_some()
        })
        .and_then(|v| str_at(&v, "cwd").map(str::to_owned))
}

fn str_at<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str)
}

#[derive(Default)]
struct ParseErrors {
    count: u32,
    first: String,
}

#[derive(Default)]
struct Transcript {
    messages: Vec<Message>,
    first_cwd: Option<String>,
    branch: Option<String>,
    title: Option<String>,
    first_ts: Option<DateTime<Utc>>,
    last_ts: Option<DateTime<Utc>>,
    /// Model per assistant line, in order, for `Session::models`.
    model_uses: Vec<String>,
    /// `tool_use` id → index of the message its result attaches to.
    tool_uses: HashMap<String, usize>,
    /// The last `!` shell command, waiting for its `<bash-stdout>` line.
    pending_bash: Option<usize>,
}

impl Transcript {
    fn parse(&mut self, text: &str, errors: &mut ParseErrors) {
        let complete = text.ends_with('\n');
        let lines: Vec<&str> = text.lines().collect();
        for (n, line) in lines.iter().enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            match serde_json::from_str::<Value>(line) {
                Ok(record) => self.record(&record),
                // A live session may be mid-way through appending its last line.
                Err(_) if !complete && n + 1 == lines.len() => {}
                Err(e) => {
                    if errors.count == 0 {
                        errors.first = format!("line {}: {e}", n + 1);
                    }
                    errors.count += 1;
                }
            }
        }
    }

    fn record(&mut self, r: &Value) {
        let kind = str_at(r, "type").unwrap_or_default();
        if kind == "ai-title" {
            if let Some(t) = str_at(r, "aiTitle") {
                self.title = Some(t.to_owned());
            }
            return;
        }
        if !matches!(kind, "user" | "assistant" | "system") {
            return; // attachments, api-request copies, bookkeeping, unknown types
        }
        let ts = str_at(r, "timestamp")
            .and_then(|t| DateTime::parse_from_rfc3339(t).ok())
            .map(|t| t.with_timezone(&Utc));
        if let Some(ts) = ts {
            self.first_ts = Some(self.first_ts.map_or(ts, |f| f.min(ts)));
            self.last_ts = Some(self.last_ts.map_or(ts, |l| l.max(ts)));
        }
        if kind == "system" {
            return;
        }
        if self.first_cwd.is_none() {
            self.first_cwd = str_at(r, "cwd").map(str::to_owned);
        }
        if self.branch.is_none() {
            self.branch = str_at(r, "gitBranch")
                .filter(|b| !b.is_empty() && *b != "HEAD")
                .map(str::to_owned);
        }
        let Some(message) = r.get("message") else {
            return;
        };
        if kind == "user" {
            if r.get("isMeta").and_then(Value::as_bool) == Some(true) {
                return;
            }
            self.user(message, r.get("toolUseResult"), ts);
        } else {
            self.assistant(message, ts);
        }
    }

    fn push(
        &mut self,
        role: Role,
        ts: Option<DateTime<Utc>>,
        model: Option<&str>,
        text: String,
    ) -> usize {
        let idx = self.messages.len();
        self.messages.push(Message {
            idx: idx as u32,
            role,
            ts,
            model: model.map(str::to_owned),
            text,
            lang: None,
            files: vec![],
        });
        idx
    }

    fn user(&mut self, message: &Value, result: Option<&Value>, ts: Option<DateTime<Utc>>) {
        match message.get("content") {
            Some(Value::String(s)) => self.user_text(s, ts),
            Some(Value::Array(blocks)) => {
                for block in blocks {
                    match str_at(block, "type") {
                        Some("text") => {
                            if let Some(t) = str_at(block, "text").filter(|t| !t.trim().is_empty())
                            {
                                self.push(Role::User, ts, None, t.to_owned());
                            }
                        }
                        Some("tool_result") => self.tool_result(block, result),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    fn user_text(&mut self, s: &str, ts: Option<DateTime<Utc>>) {
        if let Some(cmd) = between(s, "<bash-input>", "</bash-input>") {
            self.pending_bash = Some(self.push(Role::Shell, ts, None, cmd.to_owned()));
        } else if s.starts_with("<bash-stdout>") || s.starts_with("<bash-stderr>") {
            let output = [
                between(s, "<bash-stdout>", "</bash-stdout>"),
                between(s, "<bash-stderr>", "</bash-stderr>"),
            ]
            .into_iter()
            .flatten()
            .filter(|o| !o.trim().is_empty())
            .collect::<Vec<_>>()
            .join("\n");
            if let Some(idx) = self.pending_bash.take() {
                append(&mut self.messages[idx].text, &output);
            }
        } else if let Some(name) = between(s, "<command-name>", "</command-name>") {
            let args = between(s, "<command-args>", "</command-args>")
                .unwrap_or_default()
                .trim();
            let text = if args.is_empty() {
                name.to_owned()
            } else {
                format!("{name} {args}")
            };
            self.push(Role::User, ts, None, text);
        } else if s.starts_with("<local-command-") || s.starts_with("<command-") {
            // output of a local slash command, not a prompt
        } else if !s.trim().is_empty() {
            self.push(Role::User, ts, None, s.to_owned());
        }
    }

    fn tool_result(&mut self, block: &Value, result: Option<&Value>) {
        let Some(&idx) = str_at(block, "tool_use_id").and_then(|id| self.tool_uses.get(id)) else {
            return;
        };
        let output = match result {
            Some(Value::String(s)) => s.clone(),
            Some(r @ Value::Object(_)) => result_text(r).unwrap_or_else(|| block_text(block)),
            _ => block_text(block),
        };
        append(&mut self.messages[idx].text, &output);
    }

    fn assistant(&mut self, message: &Value, ts: Option<DateTime<Utc>>) {
        let model = str_at(message, "model").filter(|m| !m.starts_with('<'));
        if let Some(m) = model {
            self.model_uses.push(m.to_owned());
        }
        let Some(Value::Array(blocks)) = message.get("content") else {
            return;
        };
        for block in blocks {
            match str_at(block, "type") {
                Some("text") => {
                    for (role, lang, text) in
                        split_fences(str_at(block, "text").unwrap_or_default())
                    {
                        let idx = self.push(role, ts, model, text);
                        self.messages[idx].lang = lang;
                    }
                }
                Some("tool_use") => self.tool_use(block, ts, model),
                _ => {} // thinking blocks are often empty or signed only
            }
        }
    }

    fn tool_use(&mut self, block: &Value, ts: Option<DateTime<Utc>>, model: Option<&str>) {
        let name = str_at(block, "name").unwrap_or("tool");
        let input = block.get("input").cloned().unwrap_or(Value::Null);
        let path_of = |keys: &[&str]| {
            keys.iter()
                .find_map(|k| str_at(&input, k))
                .map(PathBuf::from)
        };
        let (role, text, files) = match name {
            "Bash" | "PowerShell" => (
                Role::Shell,
                str_at(&input, "command").unwrap_or_default().to_owned(),
                vec![],
            ),
            "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => {
                let file = path_of(&["file_path", "notebook_path"]);
                let text = file
                    .as_ref()
                    .map(|f| f.display().to_string())
                    .unwrap_or_default();
                (Role::Diff, text, file.into_iter().collect())
            }
            _ => {
                let files = path_of(&["file_path", "path", "notebook_path"])
                    .into_iter()
                    .collect();
                (
                    Role::Tool,
                    format!("{name} {}", summarise(&input))
                        .trim_end()
                        .to_owned(),
                    files,
                )
            }
        };
        let idx = self.push(role, ts, model, text);
        self.messages[idx].files = files;
        if let Some(id) = str_at(block, "id") {
            self.tool_uses.insert(id.to_owned(), idx);
        }
    }

    /// Distinct models, most used first, ties in order of first use.
    fn models(&self) -> Vec<String> {
        let mut counts: Vec<(String, usize)> = vec![];
        for m in &self.model_uses {
            match counts.iter_mut().find(|(n, _)| n == m) {
                Some((_, c)) => *c += 1,
                None => counts.push((m.clone(), 1)),
            }
        }
        counts.sort_by_key(|c| std::cmp::Reverse(c.1));
        counts.into_iter().map(|(m, _)| m).collect()
    }
}

fn between<'a>(s: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let start = s.find(open)? + open.len();
    let end = s[start..].find(close)? + start;
    Some(&s[start..end])
}

fn append(text: &mut String, more: &str) {
    if more.trim().is_empty() {
        return;
    }
    if !text.is_empty() {
        text.push('\n');
    }
    text.push_str(more);
}

/// The useful text of a structured `toolUseResult`: a patch, shell output or written content.
fn result_text(r: &Value) -> Option<String> {
    if let Some(Value::Array(hunks)) = r.get("structuredPatch") {
        let lines: Vec<&str> = hunks
            .iter()
            .filter_map(|h| h.get("lines").and_then(Value::as_array))
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        if !lines.is_empty() {
            return Some(lines.join("\n"));
        }
    }
    if str_at(r, "type") == Some("create") {
        if let Some(c) = str_at(r, "content") {
            return Some(c.to_owned());
        }
    }
    let streams: Vec<&str> = ["stdout", "stderr"]
        .iter()
        .filter_map(|k| str_at(r, k))
        .filter(|s| !s.is_empty())
        .collect();
    if r.get("stdout").is_some() {
        return Some(streams.join("\n"));
    }
    None
}

/// The text of a `tool_result` block's own content (a string or text blocks).
fn block_text(block: &Value) -> String {
    match block.get("content") {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(parts)) => parts
            .iter()
            .filter_map(|p| str_at(p, "text"))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

/// A one-line summary of a tool's input: its string values, in key order.
fn summarise(input: &Value) -> String {
    match input {
        Value::Object(map) => map
            .values()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(" "),
        _ => String::new(),
    }
}

/// Splits agent prose on fenced code blocks, in order: prose is `Agent`, fences are `Code`.
fn split_fences(text: &str) -> Vec<(Role, Option<String>, String)> {
    let mut out = vec![];
    let mut buf: Vec<&str> = vec![];
    let mut fence: Option<Option<String>> = None;
    let flush = |out: &mut Vec<_>, buf: &mut Vec<&str>, role, lang| {
        let joined = buf.join("\n");
        let body = if role == Role::Code {
            joined.trim_matches('\n')
        } else {
            joined.trim()
        };
        if !body.trim().is_empty() {
            out.push((role, lang, body.to_owned()));
        }
        buf.clear();
    };
    for line in text.lines() {
        if let Some(rest) = line.trim_start().strip_prefix("```") {
            match fence.take() {
                Some(lang) => flush(&mut out, &mut buf, Role::Code, lang),
                None => {
                    flush(&mut out, &mut buf, Role::Agent, None);
                    let lang = rest.trim();
                    fence = Some((!lang.is_empty()).then(|| lang.to_owned()));
                }
            }
        } else {
            buf.push(line);
        }
    }
    match fence {
        Some(lang) => flush(&mut out, &mut buf, Role::Code, lang),
        None => flush(&mut out, &mut buf, Role::Agent, None),
    }
    out
}
