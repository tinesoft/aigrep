//! GitHub Copilot CLI (`cpc`): one folder per session under `$COPILOT_HOME|~/.copilot/session-state/`,
//! holding the event log `events.jsonl` and its metadata `workspace.yaml`. Older CLIs kept the
//! store under `$XDG_STATE_HOME` or `$XDG_CONFIG_HOME` (`.copilot/session-state/`) and move it
//! on their next start; a store that was never migrated is read as the `xdg` store.
//!
//! See `.scratch/aigrep/research/harness-store-copilot-cli.md`. Event shapes follow the CLI's
//! shipped `schemas/session-events.schema.json` (1.0.124).

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde_json::Value;

use super::beside::if_any;
use super::common::{
    append, by_use, mtime, parse_ts, read_beside, read_jsonl, split_fences, str_at, tool_text,
    ParseErrors,
};
use super::{Adapter, AdapterWarning, Listing, Lost, Sink, StoreFile};
use crate::model::{
    AdapterInfo, Family, HarnessId, Message, ResumeSpec, Role, Session, SessionKey, SessionKind,
    StoreDesc, Support,
};
use crate::Env;

pub struct CopilotCli;

const RESUME: ResumeSpec = ResumeSpec::Command {
    template: "copilot --resume {id}",
    from_project: false,
};

static INFO: AdapterInfo = AdapterInfo {
    id: HarnessId::Cpc,
    name: "Copilot CLI",
    family: Family::GitHub,
    support: Support::Full,
    stores: &[
        StoreDesc {
            id: "session-state",
            label: "~/.copilot/session-state",
            priority: 2,
            resume: RESUME,
        },
        StoreDesc {
            id: "xdg",
            label: "$XDG_STATE_HOME/.copilot/session-state (not migrated)",
            priority: 1,
            resume: RESUME,
        },
    ],
};

/// The event format versions (`session.start.data.version`) this adapter knows.
const KNOWN_VERSIONS: &[i64] = &[1];

const EVENTS: &str = "events.jsonl";
const WORKSPACE: &str = "workspace.yaml";

impl Adapter for CopilotCli {
    fn info(&self) -> &'static AdapterInfo {
        &INFO
    }

    fn discover(&self, env: &Env, listing: &Listing) -> Vec<StoreFile> {
        let mut out = vec![];
        if let Some(home) = env.var("COPILOT_HOME") {
            scan(
                listing,
                &Path::new(home).join("session-state"),
                "session-state",
                &mut out,
            );
            return out;
        }
        scan(
            listing,
            &env.home().join(".copilot/session-state"),
            "session-state",
            &mut out,
        );
        let xdg = |var: &str, default: &str| {
            env.var(var)
                .map(PathBuf::from)
                .unwrap_or_else(|| env.home().join(default))
        };
        for base in [
            xdg("XDG_STATE_HOME", ".local/state"),
            xdg("XDG_CONFIG_HOME", ".config"),
        ] {
            scan(
                listing,
                &base.join(".copilot/session-state"),
                "xdg",
                &mut out,
            );
        }
        out
    }

    fn beside(&self, file: &StoreFile) -> Vec<PathBuf> {
        let workspace = file.path.with_file_name(WORKSPACE);
        if_any(workspace).into_iter().collect()
    }

    fn read(&self, file: &StoreFile, _env: &Env, out: &mut dyn Sink) {
        if file.path.file_name().is_some_and(|n| n != EVENTS) {
            out.warning(
                AdapterWarning::UnknownSchema {
                    version: "legacy flat session transcript".into(),
                },
                Lost::Unknown,
            );
            return;
        }
        let text = match fs::read(&file.path) {
            Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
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
        let dir = file.path.parent().unwrap_or(Path::new(""));
        let mut log = Log::default();
        let mut errors = ParseErrors::default();
        read_jsonl(&text, &mut errors, |r| log.event(r));
        log.flush();
        // Only its first event names the session for sure.
        let lost = Lost::unless(log.id.is_some());
        errors.report(lost.clone(), out);
        match log.version {
            None => out.warning(
                AdapterWarning::UnknownSchema {
                    version: "events without session.start".into(),
                },
                Lost::Unknown,
            ),
            Some(v) if !KNOWN_VERSIONS.contains(&v) => out.warning(
                AdapterWarning::UnknownSchema {
                    version: format!("event format {v}"),
                },
                lost,
            ),
            Some(_) => {}
        }
        let Ok(ws) = read_beside(&dir.join(WORKSPACE), out) else {
            return;
        };
        let ws = ws.map(|t| flat_yaml(&t)).unwrap_or_default();
        let ws_get = |k: &str| ws.get(k).cloned();
        let Some(id) = log
            .id
            .clone()
            .or_else(|| ws_get("id"))
            .or_else(|| dir.file_name().map(|n| n.to_string_lossy().into_owned()))
        else {
            return;
        };
        let started = log
            .started
            .or_else(|| ws_get("created_at").as_deref().and_then(parse_ts))
            .or(log.first_ts)
            .unwrap_or_else(|| mtime(&file.path));
        let updated = log.last_ts.unwrap_or(started).max(started);
        out.session(Session {
            key: SessionKey {
                harness: HarnessId::Cpc,
                id,
            },
            synthetic_id: false,
            store: file.store,
            source_path: file.path.clone(),
            project: ws_get("cwd").or_else(|| log.cwd.clone()).map(PathBuf::from),
            title: ws_get("name").or_else(|| log.title.clone()),
            branch: ws_get("branch").or_else(|| log.branch.clone()),
            models: by_use(&log.model_uses),
            started,
            updated,
            kind: SessionKind::Main,
            parent: None,
            forked_from: None,
            imported_from: None,
            resume_off: None,
            messages: log.messages,
        });
    }
}

/// Every session folder with an event log under `dir`, plus legacy flat `<id>.jsonl` files
/// (reported as unsupported).
fn scan(listing: &Listing, dir: &Path, store: &'static str, out: &mut Vec<StoreFile>) {
    for entry in listing.entries(dir) {
        let events = entry.join(EVENTS);
        if events.is_file() {
            out.push(StoreFile::file(events, store));
        } else if entry.extension().is_some_and(|e| e == "jsonl") && entry.is_file() {
            out.push(StoreFile::file(entry, store));
        }
    }
}

/// Top-level `key: value` scalars of a YAML mapping. Nested blocks and block scalars are skipped.
fn flat_yaml(text: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for line in text.lines() {
        if line.starts_with([' ', '\t', '#', '-']) {
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        let value = if value.starts_with('"') {
            serde_json::from_str::<String>(value).ok()
        } else if let Some(inner) = value.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')) {
            Some(inner.replace("''", "'"))
        } else {
            let plain = value.split(" #").next().unwrap_or("").trim();
            (!matches!(plain, "" | "~" | "null" | "|" | ">" | "|-" | ">-"))
                .then(|| plain.to_owned())
        };
        if let Some(v) = value.filter(|v| !v.is_empty()) {
            out.insert(key.trim().to_owned(), v);
        }
    }
    out
}

/// The session as read from its event log.
#[derive(Default)]
struct Log {
    id: Option<String>,
    version: Option<i64>,
    started: Option<DateTime<Utc>>,
    first_ts: Option<DateTime<Utc>>,
    last_ts: Option<DateTime<Utc>>,
    cwd: Option<String>,
    branch: Option<String>,
    title: Option<String>,
    model: Option<String>,
    model_uses: Vec<String>,
    messages: Vec<Message>,
    /// Tool call id → index of its message.
    calls: HashMap<String, usize>,
    /// An answer still receiving chunks.
    answer: Option<Answer>,
}

struct Answer {
    api_call: Option<String>,
    text: String,
    ts: Option<DateTime<Utc>>,
    model: Option<String>,
}

impl Log {
    fn event(&mut self, r: &Value) {
        if r.get("checkpoint").and_then(Value::as_bool) == Some(true)
            || r.get("ephemeral").and_then(Value::as_bool) == Some(true)
        {
            return; // replayed copies and live-only events
        }
        let ts = str_at(r, "timestamp").and_then(parse_ts);
        if let Some(ts) = ts {
            self.first_ts = Some(self.first_ts.map_or(ts, |f| f.min(ts)));
            self.last_ts = Some(self.last_ts.map_or(ts, |l| l.max(ts)));
        }
        let data = r.get("data").unwrap_or(&Value::Null);
        let kind = str_at(r, "type").unwrap_or_default();
        if kind != "assistant.message" {
            self.flush();
        }
        match kind {
            "session.start" => {
                self.id = str_at(data, "sessionId").map(str::to_owned);
                self.version = data.get("version").and_then(Value::as_i64);
                self.started = str_at(data, "startTime").and_then(parse_ts);
                self.set_model(str_at(data, "selectedModel"));
                self.context(data.get("context"));
            }
            "session.resume" => {
                self.set_model(str_at(data, "selectedModel"));
                self.context(data.get("context"));
            }
            "session.context_changed" => self.context(Some(data)),
            "session.model_change" => self.set_model(str_at(data, "newModel")),
            "session.title_changed" => self.title = str_at(data, "title").map(str::to_owned),
            "user.message" => {
                let injected = str_at(data, "source").is_some()
                    || data.get("agentAuthored").and_then(Value::as_bool) == Some(true)
                    || data.get("isAutopilotContinuation").and_then(Value::as_bool) == Some(true);
                let text = str_at(data, "content").unwrap_or_default();
                if !injected && !text.trim().is_empty() {
                    self.push(Role::User, ts, text.to_owned());
                }
            }
            "assistant.message" => self.answer(data, ts),
            "tool.execution_start" => self.tool_start(data, ts),
            "tool.execution_complete" => self.tool_complete(data),
            _ => {} // deltas, hooks, permissions, telemetry, …
        }
    }

    fn context(&mut self, ctx: Option<&Value>) {
        let Some(ctx) = ctx else { return };
        if let Some(cwd) = str_at(ctx, "cwd") {
            self.cwd = Some(cwd.to_owned());
        }
        if let Some(branch) = str_at(ctx, "branch") {
            self.branch = Some(branch.to_owned());
        }
    }

    fn set_model(&mut self, model: Option<&str>) {
        if let Some(m) = model {
            self.model = Some(m.to_owned());
        }
    }

    fn push(&mut self, role: Role, ts: Option<DateTime<Utc>>, text: String) -> usize {
        self.push_with(role, ts, text, None)
    }

    fn push_with(
        &mut self,
        role: Role,
        ts: Option<DateTime<Utc>>,
        text: String,
        model: Option<String>,
    ) -> usize {
        let model = (role != Role::User)
            .then(|| model.or_else(|| self.model.clone()))
            .flatten();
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

    /// One model call's answer may come as several chunks sharing an `apiCallId`.
    fn answer(&mut self, data: &Value, ts: Option<DateTime<Utc>>) {
        let call = str_at(data, "apiCallId").map(str::to_owned);
        let content = str_at(data, "content").unwrap_or_default();
        let model = str_at(data, "model").map(str::to_owned);
        let continues = data.get("chunkIndex").and_then(Value::as_u64).unwrap_or(0) > 0;
        match &mut self.answer {
            Some(a) if continues && call.is_some() && a.api_call == call => {
                a.text.push_str(content)
            }
            _ => {
                self.flush();
                self.answer = Some(Answer {
                    api_call: call,
                    text: content.to_owned(),
                    ts,
                    model,
                });
            }
        }
    }

    fn flush(&mut self) {
        let Some(Answer {
            text, ts, model, ..
        }) = self.answer.take()
        else {
            return;
        };
        for (role, lang, part) in split_fences(&text) {
            let idx = self.push_with(role, ts, part, model.clone());
            self.messages[idx].lang = lang;
        }
    }

    fn tool_start(&mut self, data: &Value, ts: Option<DateTime<Utc>>) {
        let name = str_at(data, "toolName").unwrap_or("tool");
        let args = data.get("arguments").unwrap_or(&Value::Null);
        let shell = data.get("shellToolInfo");
        let idx = if shell.is_some() || matches!(name, "bash" | "powershell" | "local_shell") {
            let cmd = shell
                .and_then(|s| str_at(s, "displayCommand"))
                .or_else(|| str_at(args, "command"))
                .unwrap_or_default();
            self.push(Role::Shell, ts, cmd.to_owned())
        } else {
            let idx = self.push(Role::Tool, ts, tool_text(name, args));
            if let Some(path) = ["path", "file_path"].iter().find_map(|k| str_at(args, k)) {
                self.messages[idx].files.push(PathBuf::from(path));
            }
            idx
        };
        if let Some(id) = str_at(data, "toolCallId") {
            self.calls.insert(id.to_owned(), idx);
        }
    }

    fn tool_complete(&mut self, data: &Value) {
        let Some(&idx) = str_at(data, "toolCallId").and_then(|id| self.calls.get(id)) else {
            return;
        };
        let result = data.get("result").unwrap_or(&Value::Null);
        let detailed = str_at(result, "detailedContent");
        let content = str_at(result, "content");
        let edits: Vec<PathBuf> = data
            .get("fileEdits")
            .and_then(Value::as_array)
            .map(|e| {
                e.iter()
                    .filter_map(|f| str_at(f, "path").map(PathBuf::from))
                    .collect()
            })
            .unwrap_or_default();
        let msg = &mut self.messages[idx];
        if !edits.is_empty() && msg.role == Role::Tool {
            msg.role = Role::Diff;
            msg.text = detailed.or(content).unwrap_or_default().to_owned();
            msg.files = edits;
        } else {
            append(&mut msg.text, detailed.or(content).unwrap_or_default());
            for f in edits {
                if !msg.files.contains(&f) {
                    msg.files.push(f);
                }
            }
        }
        if let Some(code) = data
            .get("shellExecution")
            .and_then(|s| s.get("exitCode"))
            .and_then(Value::as_i64)
            .filter(|c| *c != 0)
        {
            append(&mut msg.text, &format!("[exit {code}]"));
        }
        if let Some(err) = data.get("error").and_then(|e| str_at(e, "message")) {
            append(&mut msg.text, err);
        }
    }
}
