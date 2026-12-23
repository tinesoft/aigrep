//! Mistral Vibe (`vib`): sessions under the save dir, `$VIBE_HOME|~/.vibe` + `/logs/session/`
//! (or `[session_logging] save_dir` in `$VIBE_HOME/config.toml`), in two generations:
//!
//! - `unified/<id>/` (Vibe 3.x): `CURRENT` names a generation, whose `manifest.json` names the
//!   transcript projection (`projection-state.json`), its entries inline or detached into
//!   content-addressed `chunks/<sha256>.json[.gz]`. One rescan unit per `CURRENT`.
//! - `session_<ts>_<id8>/` (Vibe 2.x): `meta.json` + an OpenAI-style `messages.jsonl`, with no
//!   per-message times. One rescan unit per `messages.jsonl`. Vibe 3 imports these on resume
//!   (under a new id) and never changes them.
//!
//! See `.scratch/aigrep/research/harness-store-mistral-vibe.md`. Only the last committed
//! generation is read: journals of a running turn are not replayed. Lease files under
//! `unified/active/` are never opened.

use std::collections::HashMap;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use chrono::{DateTime, Local, NaiveDateTime, TimeZone, Utc};
use serde_json::Value;

use super::common::{
    append, by_use, mtime, parse_ts, split_fences, str_at, tool_text, ParseErrors,
};
use super::{Adapter, AdapterWarning, Listing, Lost, Sink, StoreFile};
use crate::model::{
    AdapterInfo, Family, HarnessId, Message, ResumeSpec, Role, Session, SessionKey, SessionKind,
    StoreDesc, Support,
};
use crate::Env;

pub struct Vibe;

/// Takes the full id or its 8-character prefix, from any folder. A legacy session resumes
/// into a new unified session.
const RESUME: ResumeSpec = ResumeSpec::Command {
    template: "vibe --resume {id}",
    from_project: false,
};

static INFO: AdapterInfo = AdapterInfo {
    id: HarnessId::Vib,
    name: "Vibe",
    family: Family::Mistral,
    support: Support::Partial,
    stores: &[
        StoreDesc {
            id: "unified",
            label: "~/.vibe/logs/session/unified",
            priority: 2,
            resume: RESUME,
        },
        StoreDesc {
            id: "legacy",
            label: "~/.vibe/logs/session (2.x)",
            priority: 1,
            resume: RESUME,
        },
    ],
};

const STORE_FORMAT: &str = "mistral.vibe.unified-session-store/v1";
/// The newest `store_format_minor` Vibe 3.2.2 reads.
const MAX_MINOR: u64 = 12;
const SHELL_TOOLS: &[&str] = &["bash", "shell", "run_command"];

fn vibe_home(env: &Env) -> PathBuf {
    env.var("VIBE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| env.home().join(".vibe"))
}

/// The save dir: `[session_logging] save_dir` from `config.toml`, else `<vibe home>/logs/session`.
fn save_dir(env: &Env, listing: &Listing) -> PathBuf {
    let home = vibe_home(env);
    let config = fs::read_to_string(home.join("config.toml"));
    if config
        .as_ref()
        .is_err_and(|e| e.kind() != io::ErrorKind::NotFound)
    {
        listing.settings_unread();
    }
    config
        .ok()
        .and_then(|toml| configured_save_dir(&toml))
        .map(|dir| match dir.strip_prefix("~/") {
            Some(rest) => env.home().join(rest),
            None => PathBuf::from(dir),
        })
        .unwrap_or_else(|| home.join("logs/session"))
}

/// Just enough TOML for one key: `save_dir = "…"` (or `'…'`) in `[session_logging]`.
fn configured_save_dir(toml: &str) -> Option<String> {
    let mut section = "";
    for line in toml.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = name.trim();
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if section != "session_logging" || key.trim() != "save_dir" {
            continue;
        }
        let value = value.trim();
        let dir = if let Some(v) = value.strip_prefix('"') {
            let v = &v[..v.find('"')?];
            v.replace("\\\\", "\u{0}")
                .replace("\\\"", "\"")
                .replace('\u{0}', "\\")
        } else {
            let v = value.strip_prefix('\'')?;
            v[..v.find('\'')?].to_owned()
        };
        return (!dir.is_empty()).then_some(dir);
    }
    None
}

impl Adapter for Vibe {
    fn info(&self) -> &'static AdapterInfo {
        &INFO
    }

    fn discover(&self, env: &Env, listing: &Listing) -> Vec<StoreFile> {
        let root = save_dir(env, listing);
        let unified = listing
            .dirs(&root.join("unified"))
            .into_iter()
            .map(|d| d.join("CURRENT"))
            .filter(|p| p.is_file())
            .map(|p| StoreFile::file(p, "unified"));
        let legacy = listing
            .dirs(&root)
            .into_iter()
            .filter(|d| {
                d.file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with("session_"))
            })
            .map(|d| d.join("messages.jsonl"))
            .filter(|p| p.is_file())
            .filter(|p| {
                let whole = p.with_file_name("meta.json").is_file();
                if !whole {
                    // Vibe doesn't list a session without it.
                    listing.pass_over(p.clone(), None);
                }
                whole
            })
            .map(|p| StoreFile::file(p, "legacy"));
        unified.chain(legacy).collect()
    }

    fn beside(&self, file: &StoreFile) -> Vec<PathBuf> {
        let dir = file.path.parent().unwrap_or(Path::new("."));
        let mut beside = vec![dir.join("meta.json")];
        if file.store != "legacy" {
            match unified_files(dir) {
                Ok(files) => beside.extend(files),
                Err(Problem::Io(path, _)) => beside.push(path),
                // It gave no session.
                Err(Problem::Json(_) | Problem::Schema(_)) => {}
            }
        }
        beside
    }

    fn read(&self, file: &StoreFile, _env: &Env, out: &mut dyn Sink) {
        let dir = file.path.parent().unwrap_or(Path::new("."));
        let mut errors = ParseErrors::default();
        let meta = match read_json(&dir.join("meta.json")) {
            Ok(meta) => meta,
            Err(Problem::Io(path, e)) => return unreadable(out, path, e),
            Err(Problem::Json(what)) => {
                errors.add(|| what);
                errors.report(Lost::Unknown, out);
                return;
            }
            Err(Problem::Schema(version)) => {
                return out.warning(AdapterWarning::UnknownSchema { version }, Lost::Unknown)
            }
        };
        let mut t = Transcript::new(&meta);
        if file.store == "legacy" {
            match fs::read(&file.path) {
                Ok(bytes) => {
                    read_legacy(&String::from_utf8_lossy(&bytes), &mut t, &mut errors);
                }
                Err(e) => return unreadable(out, file.path.clone(), e),
            }
        } else {
            // CURRENT may move on (and old generations be collected) while we read: retry once.
            let entries = match unified_entries(dir) {
                Err(Problem::Io(_, e)) if e.kind() == io::ErrorKind::NotFound => {
                    unified_entries(dir)
                }
                r => r,
            };
            match entries {
                Ok(entries) => t.entries(&entries),
                Err(Problem::Io(path, e)) => return unreadable(out, path, e),
                Err(Problem::Json(what)) => {
                    errors.add(|| what);
                    return errors.report(Lost::Unknown, out);
                }
                Err(Problem::Schema(version)) => {
                    return out.warning(AdapterWarning::UnknownSchema { version }, Lost::Unknown)
                }
            }
        }
        errors.report(Lost::Nothing, out);
        if t.encrypted > 0 {
            out.warning(
                AdapterWarning::Encrypted { count: t.encrypted },
                Lost::Nothing,
            );
        }
        out.session(t.session(file, dir, &meta));
    }
}

fn unreadable(out: &mut dyn Sink, path: PathBuf, e: io::Error) {
    out.warning(
        AdapterWarning::StoreUnreadable {
            path,
            why: e.to_string(),
        },
        Lost::Unknown,
    );
}

enum Problem {
    Io(PathBuf, io::Error),
    /// A file that is not the JSON expected, described with its name.
    Json(String),
    Schema(String),
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn read_bytes(path: &Path) -> Result<Vec<u8>, Problem> {
    let bytes = fs::read(path).map_err(|e| Problem::Io(path.to_path_buf(), e))?;
    if path.extension().is_some_and(|e| e == "gz") {
        let mut plain = vec![];
        flate2::read::GzDecoder::new(&bytes[..])
            .read_to_end(&mut plain)
            .map_err(|e| Problem::Json(format!("{}: {e}", file_name(path))))?;
        return Ok(plain);
    }
    Ok(bytes)
}

fn read_json(path: &Path) -> Result<Value, Problem> {
    serde_json::from_slice(&read_bytes(path)?)
        .map_err(|e| Problem::Json(format!("{}: {e}", file_name(path))))
}

/// `CURRENT` → manifest → projection → chunks: the public transcript entries.
fn unified_entries(dir: &Path) -> Result<Vec<Value>, Problem> {
    let mut files = unified_files(dir)?.into_iter();
    let projection = files.next().map_or(Ok(Value::Null), |p| read_json(&p))?;
    let mut entries: Vec<Value> = projection
        .pointer("/snapshot/history/entries")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    // Detached entries: the chunks' arrays, concatenated in the descriptor's order.
    for path in files {
        match read_json(&path)? {
            Value::Array(items) => entries.extend(items),
            _ => return Err(Problem::Json(format!("{}: not an array", file_name(&path)))),
        }
    }
    Ok(entries)
}

/// The files that hold the transcript, from `CURRENT` and its manifest: the projection, then its
/// chunks in order.
fn unified_files(dir: &Path) -> Result<Vec<PathBuf>, Problem> {
    let current = read_json(&dir.join("CURRENT"))?;
    let format = str_at(&current, "store_format").unwrap_or("none");
    let minor = current
        .get("store_format_minor")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    if format != STORE_FORMAT || minor > MAX_MINOR {
        return Err(Problem::Schema(format!("{format} minor {minor}")));
    }
    if let Some(layout) = str_at(&current, "layout") {
        return Err(Problem::Schema(format!("{format} layout {layout}")));
    }
    let generation = str_at(&current, "generation")
        .ok_or_else(|| Problem::Json("CURRENT: no generation".into()))?;
    let gen_dir = dir.join("generations").join(generation);
    let manifest = read_json(&gen_dir.join("manifest.json"))?;
    let desc = manifest.get("projection_state").unwrap_or(&Value::Null);
    let mut files = vec![match str_at(desc, "path") {
        Some(p) if dir.join(p).is_file() => dir.join(p),
        Some(p) => gen_dir.join(p),
        None => gen_dir.join("projection-state.json"),
    }];
    let chunks = desc.get("chunks").and_then(Value::as_array);
    for chunk in chunks.into_iter().flatten() {
        let digest = chunk
            .as_str()
            .or_else(|| str_at(chunk, "sha256"))
            .ok_or_else(|| Problem::Json("manifest: bad chunk reference".into()))?;
        let plain = dir.join("chunks").join(format!("{digest}.json"));
        files.push(if plain.is_file() {
            plain
        } else {
            dir.join("chunks").join(format!("{digest}.json.gz"))
        });
    }
    Ok(files)
}

/// A 2.x `messages.jsonl`. A bad line is counted and skipped (Vibe itself drops the session).
fn read_legacy(text: &str, t: &mut Transcript, errors: &mut ParseErrors) {
    let complete = text.ends_with('\n');
    let lines: Vec<&str> = text.lines().collect();
    for (n, line) in lines.iter().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        match serde_json::from_str::<Value>(line) {
            Ok(m) if m.is_object() => t.legacy_message(&m),
            Err(_) if !complete && n + 1 == lines.len() => {}
            _ => errors.add(|| format!("messages.jsonl line {}: not a message", n + 1)),
        }
    }
}

/// ISO 8601; a naive time is local time, as Vibe writes it.
fn parse_time(text: &str) -> Option<DateTime<Utc>> {
    parse_ts(text).or_else(|| {
        let naive = NaiveDateTime::parse_from_str(text, "%Y-%m-%dT%H:%M:%S%.f").ok()?;
        Local
            .from_local_datetime(&naive)
            .earliest()
            .map(|t| t.with_timezone(&Utc))
    })
}

struct Transcript {
    project: Option<PathBuf>,
    messages: Vec<Message>,
    model: Option<String>,
    model_uses: Vec<String>,
    last_ts: Option<DateTime<Utc>>,
    /// Tool call id → the message its result attaches to.
    calls: HashMap<String, usize>,
    has_output: Vec<bool>,
    encrypted: u32,
}

impl Transcript {
    fn new(meta: &Value) -> Self {
        let project = str_at(meta, "origin_directory")
            .or_else(|| {
                meta.get("environment")
                    .and_then(|e| str_at(e, "working_directory"))
            })
            .filter(|p| !p.is_empty())
            .map(PathBuf::from);
        let model = meta
            .get("config")
            .and_then(|c| str_at(c, "active_model").or_else(|| str_at(c, "model_name")))
            .map(str::to_owned);
        Transcript {
            project,
            messages: vec![],
            model,
            model_uses: vec![],
            last_ts: None,
            calls: HashMap::new(),
            has_output: vec![],
            encrypted: 0,
        }
    }

    fn session(self, file: &StoreFile, dir: &Path, meta: &Value) -> Session {
        let started = str_at(meta, "start_time")
            .and_then(parse_time)
            .or_else(|| self.messages.iter().find_map(|m| m.ts))
            .unwrap_or_else(|| mtime(&file.path));
        let updated = str_at(meta, "end_time")
            .and_then(parse_time)
            .into_iter()
            .chain(self.last_ts)
            .max()
            .unwrap_or(started)
            .max(started);
        let id = str_at(meta, "session_id")
            .map(str::to_owned)
            .unwrap_or_else(|| file_name(dir));
        let mut uses = self.model_uses;
        if uses.is_empty() {
            uses.extend(self.model);
        }
        Session {
            key: key(&id),
            synthetic_id: false,
            store: file.store,
            source_path: file.path.clone(),
            project: self.project,
            title: str_at(meta, "title").map(str::to_owned),
            branch: str_at(meta, "git_branch").map(str::to_owned),
            models: by_use(&uses),
            started,
            updated,
            kind: SessionKind::Main,
            parent: None,
            // `/branch` forks and subagents both record a parent; neither is told apart in
            // the sources, so both stay visible as forks.
            forked_from: str_at(meta, "parent_session_id").map(key),
            imported_from: None,
            resume_off: None,
            messages: self.messages,
        }
    }

    fn push(&mut self, role: Role, ts: Option<DateTime<Utc>>, text: String) -> usize {
        let idx = self.messages.len();
        let model = (role != Role::User).then(|| self.model.clone()).flatten();
        if let Some(m) = &model {
            self.model_uses.push(m.clone());
        }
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

    fn prose(&mut self, text: &str, ts: Option<DateTime<Utc>>) {
        for (role, lang, text) in split_fences(text) {
            let idx = self.push(role, ts, text);
            self.messages[idx].lang = lang;
        }
    }

    fn call(&mut self, id: Option<&str>, name: &str, args: &Value, ts: Option<DateTime<Utc>>) {
        let idx = if SHELL_TOOLS.contains(&name) {
            let cmd = str_at(args, "command").unwrap_or_default().to_owned();
            self.push(Role::Shell, ts, cmd)
        } else {
            let idx = self.push(Role::Tool, ts, tool_text(name, args));
            if let Some(path) = ["path", "file_path"].iter().find_map(|k| str_at(args, k)) {
                self.messages[idx].files = vec![self.abs(path)];
            }
            idx
        };
        if let Some(id) = id {
            self.calls.insert(id.to_owned(), idx);
        }
    }

    fn output(&mut self, id: Option<&str>, output: &str) {
        if let Some(&idx) = id.and_then(|id| self.calls.get(id)) {
            if !self.has_output[idx] {
                append(&mut self.messages[idx].text, output);
                self.has_output[idx] = true;
            }
        }
    }

    fn abs(&self, path: &str) -> PathBuf {
        match &self.project {
            Some(p) if Path::new(path).is_relative() => p.join(path),
            _ => PathBuf::from(path),
        }
    }

    /// Unified store: the public history entries of the projection.
    fn entries(&mut self, entries: &[Value]) {
        for e in entries {
            let ts = e
                .get("created_at")
                .and_then(Value::as_i64)
                .and_then(DateTime::<Utc>::from_timestamp_millis);
            if let Some(updated) = e
                .get("updated_at")
                .and_then(Value::as_i64)
                .and_then(DateTime::<Utc>::from_timestamp_millis)
                .or(ts)
            {
                self.last_ts = Some(self.last_ts.map_or(updated, |l| l.max(updated)));
            }
            match str_at(e, "type") {
                Some("message") => {
                    let text = content_text(e.get("content"));
                    match str_at(e, "role") {
                        Some("user") if !text.trim().is_empty() => {
                            self.push(Role::User, ts, text);
                        }
                        Some("assistant") => self.prose(&text, ts),
                        _ => {} // context and system rows
                    }
                }
                Some("tool_call") => {
                    let name = str_at(e, "name").unwrap_or("tool");
                    let args = e.get("arguments").cloned().unwrap_or(Value::Null);
                    self.call(str_at(e, "tool_call_id"), name, &args, ts);
                }
                Some("tool_result") => {
                    let output = match e.get("result") {
                        Some(Value::String(s)) => s.clone(),
                        _ => {
                            let text = content_text(e.get("content"));
                            match (text.is_empty(), str_at(e, "error")) {
                                (true, Some(err)) => err.to_owned(),
                                _ => text,
                            }
                        }
                    };
                    self.output(str_at(e, "tool_call_id"), &output);
                }
                Some("file_change") => {
                    let mut text = String::new();
                    let mut files = vec![];
                    for c in e
                        .get("changes")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                    {
                        if let Some(path) = str_at(c, "path") {
                            append(&mut text, path);
                            files.push(self.abs(path));
                        }
                        append(&mut text, str_at(c, "diff").unwrap_or_default());
                    }
                    let idx = self.push(Role::Diff, ts, text);
                    self.messages[idx].files = files;
                }
                Some("checkpoint") if str_at(e, "checkpoint_kind") == Some("model_change") => {
                    if let Some(m) = e.get("details").and_then(|d| str_at(d, "model")) {
                        self.model = Some(m.to_owned());
                    }
                }
                Some("encrypted") => self.encrypted += 1,
                _ => {} // reasoning, plan, notice, error, resource, unknown
            }
        }
    }

    /// Vibe 2.x: one OpenAI-style chat message.
    fn legacy_message(&mut self, m: &Value) {
        if m.get("injected").and_then(Value::as_bool) == Some(true) {
            return;
        }
        let text = content_text(m.get("content"));
        match str_at(m, "role") {
            Some("user") if !text.trim().is_empty() => {
                let role = match m.get("manual_shell").and_then(Value::as_bool) {
                    Some(true) => Role::Shell,
                    _ => Role::User,
                };
                self.push(role, None, text);
            }
            Some("assistant") => {
                self.prose(&text, None);
                for call in m
                    .get("tool_calls")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    let f = call.get("function").unwrap_or(&Value::Null);
                    let args = str_at(f, "arguments")
                        .and_then(|a| serde_json::from_str::<Value>(a).ok())
                        .unwrap_or(Value::Null);
                    let name = str_at(f, "name").unwrap_or("tool");
                    self.call(str_at(call, "id"), name, &args, None);
                }
            }
            Some("tool") => self.output(str_at(m, "tool_call_id"), &text),
            _ => {} // system
        }
    }
}

fn key(id: &str) -> SessionKey {
    SessionKey {
        harness: HarnessId::Vib,
        id: id.to_owned(),
    }
}

/// A string, or content blocks' text.
fn content_text(content: Option<&Value>) -> String {
    match content {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(blocks)) => blocks
            .iter()
            .filter_map(|b| str_at(b, "text"))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}
