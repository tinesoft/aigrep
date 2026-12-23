//! Cursor (`cur`, now the Grok Build desktop app; its stores did not move):
//! - `ide`: agent transcripts, `~/.cursor/projects/<slug>/agent-transcripts/<id>.jsonl` (or
//!   `<id>/<id>.jsonl` with `<id>/subagents/*.jsonl`). They record no project, time or model, so
//!   they are enriched from the editor's `state.vscdb` databases (through cached snapshot copies):
//!   `globalStorage` holds `composerData:<id>` headers (title, times, model), each
//!   `workspaceStorage/<hash>` lists its composer ids next to its `workspace.json` folder. A
//!   transcript no workspace lists gets the workspace whose folder has its slug.
//! - `cli`: the `agent` CLI's `~/.cursor/chats/<hash>/<agentId>/store.db` (and ACP sessions'
//!   `~/.cursor/acp-sessions/<id>/store.db`): hex JSON `meta`, JSON message blobs and protobuf
//!   roots listing them in order. The CLI also writes a transcript; the `store.db` copy wins.
//!
//! Only CLI sessions resume: an IDE id passed to `agent --resume` clobbers its transcript.
//! See `.scratch/aigrep/research/harness-store-cursor.md`.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use chrono::{DateTime, FixedOffset, NaiveDateTime, TimeZone, Utc};
use rusqlite::{Connection, OpenFlags};
use serde_json::Value;

use super::common::{
    append, between, by_use, mtime, split_fences, str_at, ParseErrors, SUBAGENT_RESUME_OFF,
};
use super::formats::vscode::{item, text_of, uri_path, user_dirs, workspace_folder, DbCache};
use super::listing::entries;
use super::{Adapter, AdapterWarning, Listing, Lost, Sink, StoreFile};
use crate::model::{
    AdapterInfo, Family, HarnessId, Message, ResumeSpec, Role, Session, SessionKey, SessionKind,
    StoreDesc, Support,
};
use crate::Env;

pub struct Cursor;

static INFO: AdapterInfo = AdapterInfo {
    id: HarnessId::Cur,
    name: "Cursor",
    family: Family::Editors,
    support: Support::Partial,
    stores: &[
        StoreDesc {
            id: "cli",
            label: "~/.cursor/chats",
            priority: 2,
            resume: ResumeSpec::Command {
                template: "agent --resume {id} --workspace {project}",
                from_project: false,
            },
        },
        StoreDesc {
            id: "ide",
            label: "~/.cursor/projects/*/agent-transcripts + state.vscdb",
            priority: 1,
            resume: ResumeSpec::Unavailable {
                reason: "editor sessions reopen in the editor only",
            },
        },
    ],
};

/// A `composerData:<id>` header from the global `state.vscdb`.
#[derive(Debug, Default)]
struct Composer {
    title: Option<String>,
    created: Option<DateTime<Utc>>,
    updated: Option<DateTime<Utc>>,
    model: Option<String>,
}

static COMPOSERS: DbCache<HashMap<String, Composer>> = DbCache::new();
static WORKSPACE_COMPOSERS: DbCache<HashSet<String>> = DbCache::new();

fn cursor_root(env: &Env) -> PathBuf {
    env.home().join(".cursor")
}

impl Adapter for Cursor {
    fn info(&self) -> &'static AdapterInfo {
        &INFO
    }

    fn discover(&self, env: &Env, listing: &Listing) -> Vec<StoreFile> {
        let root = cursor_root(env);
        let mut out = vec![];
        for project in listing.dirs(&root.join("projects")) {
            for entry in listing.entries(&project.join("agent-transcripts")) {
                if entry.is_dir() {
                    let name = entry.file_name().unwrap_or_default().to_os_string();
                    let main = entry.join(&name).with_extension("jsonl");
                    let mut other = name.clone();
                    other.push(".jsonl");
                    let main = listing.first_file([main, entry.join(other)]);
                    out.extend(main.map(|p| StoreFile::file(p, "ide")));
                    for sub in listing.entries(&entry.join("subagents")) {
                        if sub.extension().is_some_and(|e| e == "jsonl") && sub.is_file() {
                            out.push(StoreFile::file(sub, "ide"));
                        }
                    }
                } else if entry
                    .extension()
                    .is_some_and(|e| e == "jsonl" || e == "txt")
                {
                    out.push(StoreFile::file(entry, "ide"));
                }
            }
        }
        let chats = listing
            .dirs(&root.join("chats"))
            .into_iter()
            .flat_map(|hash| listing.dirs(&hash));
        let acp = listing.dirs(&root.join("acp-sessions"));
        for dir in chats.chain(acp) {
            let db = dir.join("store.db");
            if db.is_file() {
                out.push(StoreFile::sqlite(db, "cli"));
            }
        }
        out
    }

    fn read(&self, file: &StoreFile, env: &Env, out: &mut dyn Sink) {
        if file.sqlite {
            read_cli(file, out);
        } else if file.path.extension().is_some_and(|e| e == "txt") {
            out.warning(
                AdapterWarning::UnknownSchema {
                    version: "legacy .txt agent transcript".into(),
                },
                Lost::Unknown,
            );
        } else {
            read_transcript(file, env, out);
        }
    }
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn ms(v: Option<&Value>) -> Option<DateTime<Utc>> {
    Utc.timestamp_millis_opt(v?.as_i64()?).single()
}

/// The slug Cursor names a project folder after: every run of non-alphanumerics becomes `-`.
fn slug(path: &Path) -> String {
    let mut out = String::new();
    for c in path.to_string_lossy().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_owned()
}

fn load_composers(conn: &Connection) -> rusqlite::Result<HashMap<String, Composer>> {
    // A key range, not a scan: the table can hold gigabytes of other blobs.
    let mut stmt = conn.prepare(
        "SELECT key, value FROM cursorDiskKV WHERE key >= 'composerData:' AND key < 'composerData;'",
    )?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, text_of(r.get_ref(1)?))))?;
    let mut out = HashMap::new();
    for row in rows {
        let (key, value) = row?;
        let Some(v) = value.and_then(|t| serde_json::from_str::<Value>(&t).ok()) else {
            continue;
        };
        let id = key.trim_start_matches("composerData:").to_owned();
        out.insert(
            id,
            Composer {
                title: str_at(&v, "name")
                    .filter(|n| !n.trim().is_empty())
                    .map(str::to_owned),
                created: ms(v.get("createdAt")),
                updated: ms(v.get("lastUpdatedAt")),
                model: v
                    .get("modelConfig")
                    .and_then(|m| str_at(m, "modelName"))
                    .map(str::to_owned),
            },
        );
    }
    Ok(out)
}

fn load_workspace_composers(conn: &Connection) -> rusqlite::Result<HashSet<String>> {
    let mut out = HashSet::new();
    for key in ["composer.composerData", "composer.composerHeaders"] {
        let list = item(conn, key)?;
        let all = list.as_ref().and_then(|l| l.get("allComposers"));
        for c in all.and_then(Value::as_array).into_iter().flatten() {
            out.extend(str_at(c, "composerId").map(str::to_owned));
        }
    }
    Ok(out)
}

/// What the editor databases say about one transcript.
struct Enriched {
    composer: Option<Arc<HashMap<String, Composer>>>,
    project: Option<PathBuf>,
}

fn enrich(id: &str, project_slug: &str, env: &Env, out: &mut dyn Sink) -> Enriched {
    let mut composer = None;
    let mut by_id = None;
    let mut by_slug = None;
    for user in user_dirs(env, &["Cursor"]) {
        if composer.is_none() {
            let db = user.join("globalStorage/state.vscdb");
            composer = COMPOSERS
                .get(&db, env, out, load_composers)
                .filter(|c| c.contains_key(id));
        }
        // Without it the session only lacks its project.
        for ws in entries(&user.join("workspaceStorage")).0 {
            if by_id.is_some() {
                break;
            }
            let Some(folder) = workspace_folder(&ws) else {
                continue;
            };
            let ids = WORKSPACE_COMPOSERS.get(
                &ws.join("state.vscdb"),
                env,
                out,
                load_workspace_composers,
            );
            if ids.is_some_and(|ids| ids.contains(id)) {
                by_id = Some(folder);
            } else if by_slug.is_none() && slug(&folder) == project_slug {
                by_slug = Some(folder);
            }
        }
    }
    Enriched {
        composer,
        project: by_id.or(by_slug),
    }
}

/// `Sunday, Nov 30, 2025, 2:54 AM (UTC-8)`, the minute-precision time Cursor writes into each
/// prompt.
fn prompt_time(text: &str) -> Option<DateTime<Utc>> {
    let raw = between(text, "<timestamp>", "</timestamp>")?.trim();
    let (local, zone) = raw.split_once(" (")?;
    let local = local.split_once(", ")?.1; // drop the weekday
    let naive = NaiveDateTime::parse_from_str(local, "%b %d, %Y, %I:%M %p").ok()?;
    let zone = zone.trim_end_matches(')').strip_prefix("UTC")?;
    let offset = if zone.is_empty() {
        0
    } else {
        let sign = if zone.starts_with('-') { -1 } else { 1 };
        let (h, m) = zone[1..].split_once(':').unwrap_or((&zone[1..], "0"));
        sign * (h.parse::<i32>().ok()? * 3600 + m.parse::<i32>().ok()? * 60)
    };
    let local = FixedOffset::east_opt(offset)?
        .from_local_datetime(&naive)
        .single()?;
    Some(local.with_timezone(&Utc))
}

/// A prompt without the context Cursor wraps it in.
fn prompt_text(text: &str) -> String {
    if let Some(query) = between(text, "<user_query>", "</user_query>") {
        return query.trim().to_owned();
    }
    let mut text = text.to_owned();
    for tag in [
        "timestamp",
        "open_and_recently_viewed_files",
        "attached_files",
    ] {
        let (open, close) = (format!("<{tag}>"), format!("</{tag}>"));
        while let (Some(s), Some(e)) = (text.find(&open), text.find(&close)) {
            if e < s {
                break;
            }
            text.replace_range(s..e + close.len(), "");
        }
    }
    text.trim().to_owned()
}

struct Builder {
    messages: Vec<Message>,
    ts: Option<DateTime<Utc>>,
}

impl Builder {
    fn push(&mut self, role: Role, text: String, lang: Option<String>, files: Vec<PathBuf>) {
        if text.trim().is_empty() {
            return;
        }
        self.messages.push(Message {
            idx: self.messages.len() as u32,
            role,
            ts: self.ts,
            model: None,
            text,
            lang,
            files,
        });
    }

    fn user(&mut self, raw: &str) {
        self.ts = prompt_time(raw).or(self.ts);
        self.push(Role::User, prompt_text(raw), None, vec![]);
    }

    fn prose(&mut self, text: &str) {
        // Cursor writes redacted reasoning as a bare `[REDACTED]`.
        if text.trim() == "[REDACTED]" {
            return;
        }
        for (role, lang, body) in split_fences(text) {
            self.push(role, body, lang, vec![]);
        }
    }

    /// A tool call, by Cursor's IDE tool names and the CLI's.
    fn tool(&mut self, name: &str, input: &Value) {
        let s = |keys: &[&str]| keys.iter().find_map(|k| str_at(input, k));
        match name {
            "run_terminal_cmd" | "run_terminal_command" | "Shell" | "shell" => {
                let cmd = s(&["command", "cmd"]).unwrap_or_default();
                self.push(Role::Shell, cmd.to_owned(), None, vec![]);
            }
            "edit_file" | "search_replace" | "write" | "Write" | "StrReplace" | "Edit"
            | "MultiEdit" | "apply_patch" => {
                let path = s(&["target_file", "file_path", "path"]);
                let mut text = path.unwrap_or_default().to_owned();
                let body = ["code_edit", "new_string", "contents", "content", "patch"];
                append(&mut text, s(&body).unwrap_or_default());
                let files = path.map(PathBuf::from).into_iter().collect();
                self.push(Role::Diff, text, None, files);
            }
            _ => {
                let keys = ["target_file", "path", "file_path", "query", "pattern"];
                let arg = s(&keys)
                    .map(str::to_owned)
                    .or_else(|| s(&["command", "url", "glob_pattern"]).map(str::to_owned))
                    .unwrap_or_else(|| {
                        if input.is_null() {
                            String::new()
                        } else {
                            input.to_string()
                        }
                    });
                self.push(
                    Role::Tool,
                    format!("{name} {arg}").trim().to_owned(),
                    None,
                    vec![],
                );
            }
        }
    }

    /// A tool's output, appended to the call it answers (the last tool or shell message).
    fn result(&mut self, text: &str) {
        let last = self
            .messages
            .iter_mut()
            .rev()
            .find(|m| matches!(m.role, Role::Tool | Role::Shell | Role::Diff));
        if let Some(m) = last {
            append(&mut m.text, text);
        }
    }
}

fn content_items(message: &Value) -> Vec<Value> {
    match message.get("content") {
        Some(Value::String(s)) => vec![serde_json::json!({"type": "text", "text": s})],
        Some(Value::Array(items)) => items.clone(),
        _ => vec![],
    }
}

fn read_transcript(file: &StoreFile, env: &Env, out: &mut dyn Sink) {
    let text = match fs::read_to_string(&file.path) {
        Ok(text) => text,
        Err(e) => {
            return out.warning(
                AdapterWarning::StoreUnreadable {
                    path: file.path.clone(),
                    why: e.to_string(),
                },
                Lost::Unknown,
            )
        }
    };
    let mut errors = ParseErrors::default();
    let name = name_of(&file.path);
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let mut b = Builder {
        messages: vec![],
        ts: None,
    };
    for (n, line) in lines.iter().enumerate() {
        let record: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(_) if n + 1 == lines.len() => break, // a write in progress
            Err(e) => {
                errors.add(|| format!("{name}:{}: {e}", n + 1));
                continue;
            }
        };
        let message = record.get("message").unwrap_or(&Value::Null);
        let user = str_at(&record, "role") == Some("user");
        for item in content_items(message) {
            match (str_at(&item, "type"), user) {
                (Some("text"), true) => b.user(str_at(&item, "text").unwrap_or_default()),
                (Some("text"), false) => b.prose(str_at(&item, "text").unwrap_or_default()),
                (Some("tool_use"), _) => b.tool(
                    str_at(&item, "name").unwrap_or("tool"),
                    item.get("input").unwrap_or(&Value::Null),
                ),
                _ => {}
            }
        }
    }
    errors.report(Lost::unless(!b.messages.is_empty()), out);
    if b.messages.is_empty() {
        return;
    }
    // `<project slug>/agent-transcripts/[<parent>/subagents/]<id>.jsonl`
    let id = file
        .path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let parent = file
        .path
        .parent()
        .filter(|d| d.file_name().is_some_and(|n| n == "subagents"))
        .and_then(Path::parent)
        .map(name_of);
    let project_slug = file
        .path
        .ancestors()
        .find(|a| a.file_name().is_some_and(|n| n == "agent-transcripts"))
        .and_then(Path::parent)
        .map(name_of)
        .unwrap_or_default();
    let lookup = parent.as_deref().unwrap_or(&id);
    let enriched = enrich(lookup, &project_slug, env, out);
    let composer = enriched
        .composer
        .as_ref()
        .and_then(|c| c.get(&id).or_else(|| c.get(lookup)));
    let own = |f: fn(&Composer) -> Option<DateTime<Utc>>| {
        parent.is_none().then(|| composer.and_then(f)).flatten()
    };
    let first = b.messages.iter().find_map(|m| m.ts);
    let last = b.messages.iter().filter_map(|m| m.ts).max();
    let fallback = mtime(&file.path);
    let started = own(|c| c.created).or(first).unwrap_or(fallback);
    let updated = own(|c| c.updated).or(last).unwrap_or(fallback).max(started);
    let model = composer.and_then(|c| c.model.clone());
    for m in &mut b.messages {
        if m.role != Role::User {
            m.model = model.clone();
        }
    }
    let key = |id: String| SessionKey {
        harness: HarnessId::Cur,
        id,
    };
    out.session(Session {
        key: key(id),
        synthetic_id: false,
        store: file.store,
        source_path: file.path.clone(),
        project: enriched.project,
        title: if parent.is_some() {
            None
        } else {
            composer.and_then(|c| c.title.clone())
        },
        branch: None, // Cursor records no branch per session
        models: model.into_iter().collect(),
        started,
        updated,
        kind: if parent.is_some() {
            SessionKind::Subagent
        } else {
            SessionKind::Main
        },
        resume_off: parent.as_ref().map(|_| SUBAGENT_RESUME_OFF.to_owned()),
        parent: parent.map(key),
        forked_from: None,
        imported_from: None,
        messages: b.messages,
    });
}

/// One protobuf "root" of a CLI `store.db`: the message blob ids in order (field 1), the
/// workspace URI (field 9) and a time in ms (field 26).
#[derive(Default)]
struct Root {
    ids: Vec<String>,
    workspace: Option<String>,
    ms: Option<i64>,
}

fn varint(buf: &[u8], pos: &mut usize) -> Option<u64> {
    let mut out = 0u64;
    for shift in (0..64).step_by(7) {
        let b = *buf.get(*pos)?;
        *pos += 1;
        out |= u64::from(b & 0x7F) << shift;
        if b & 0x80 == 0 {
            return Some(out);
        }
    }
    None
}

fn parse_root(buf: &[u8]) -> Root {
    let mut root = Root::default();
    let mut pos = 0;
    while pos < buf.len() {
        let Some(key) = varint(buf, &mut pos) else {
            break;
        };
        let (field, wire) = (key >> 3, key & 7);
        match wire {
            0 => {
                let Some(v) = varint(buf, &mut pos) else {
                    break;
                };
                if field == 26 {
                    root.ms = i64::try_from(v).ok();
                }
            }
            1 => pos += 8,
            5 => pos += 4,
            2 => {
                let Some(len) = varint(buf, &mut pos).and_then(|l| usize::try_from(l).ok()) else {
                    break;
                };
                let Some(bytes) = buf.get(pos..pos.saturating_add(len)) else {
                    break;
                };
                pos += len;
                match field {
                    1 if len == 32 => root
                        .ids
                        .push(bytes.iter().map(|b| format!("{b:02x}")).collect()),
                    9 => root.workspace = std::str::from_utf8(bytes).ok().map(str::to_owned),
                    _ => {}
                }
            }
            _ => break,
        }
    }
    root
}

fn hex_decode(text: &str) -> Option<Vec<u8>> {
    let t = text.trim().as_bytes();
    if !t.len().is_multiple_of(2) {
        return None;
    }
    t.chunks(2)
        .map(|p| u8::from_str_radix(std::str::from_utf8(p).ok()?, 16).ok())
        .collect()
}

fn read_cli(file: &StoreFile, out: &mut dyn Sink) {
    let unreadable = |out: &mut dyn Sink, why: String| {
        out.warning(
            AdapterWarning::StoreUnreadable {
                path: file.path.clone(),
                why,
            },
            Lost::Unknown,
        )
    };
    let opened = match &file.snapshot {
        Some(copy) => Connection::open_with_flags(copy, OpenFlags::SQLITE_OPEN_READ_WRITE),
        None => Connection::open_with_flags(&file.path, OpenFlags::SQLITE_OPEN_READ_ONLY),
    };
    let conn = match opened {
        Ok(conn) => conn,
        Err(e) => return unreadable(out, e.to_string()),
    };
    let meta: Option<Value> =
        match conn.query_row("SELECT value FROM meta WHERE key = '0'", [], |r| {
            Ok(text_of(r.get_ref(0)?))
        }) {
            Ok(text) => text.and_then(|t| {
                let bytes = hex_decode(&t).unwrap_or_else(|| t.into_bytes());
                serde_json::from_slice(&bytes).ok()
            }),
            Err(rusqlite::Error::QueryReturnedNoRows) => None,
            Err(e) => {
                return out.warning(
                    AdapterWarning::UnknownSchema {
                        version: format!("cursor store.db: {e}"),
                    },
                    Lost::Unknown,
                )
            }
        };
    let blobs: Vec<(String, Vec<u8>)> = match conn
        .prepare("SELECT id, data FROM blobs ORDER BY rowid")
        .and_then(|mut s| {
            s.query_map([], |r| {
                let data = match r.get_ref(1)? {
                    rusqlite::types::ValueRef::Blob(b) | rusqlite::types::ValueRef::Text(b) => {
                        b.to_vec()
                    }
                    _ => vec![],
                };
                Ok((r.get::<_, String>(0)?, data))
            })?
            .collect()
        }) {
        Ok(blobs) => blobs,
        Err(e) => {
            return out.warning(
                AdapterWarning::UnknownSchema {
                    version: format!("cursor store.db: {e}"),
                },
                Lost::Unknown,
            )
        }
    };
    let mut errors = ParseErrors::default();
    let mut json: HashMap<String, Value> = HashMap::new();
    let mut json_order = vec![];
    let mut roots = vec![];
    for (id, data) in &blobs {
        if data.first() == Some(&b'{') {
            match serde_json::from_slice::<Value>(data) {
                Ok(v) => {
                    json_order.push(id.clone());
                    json.insert(id.to_lowercase(), v);
                }
                Err(e) => errors.add(|| format!("blob {}: {e}", &id[..id.len().min(12)])),
            }
        } else {
            roots.push(parse_root(data));
        }
    }
    // Merge every root in order: the latest drops messages it summarized.
    let mut order: Vec<String> = vec![];
    let mut seen = HashSet::new();
    for id in roots.iter().flat_map(|r| &r.ids) {
        if json.contains_key(id) && seen.insert(id.clone()) {
            order.push(id.clone());
        }
    }
    if order.is_empty() {
        order = json_order.iter().map(|i| i.to_lowercase()).collect();
    }
    let meta = meta.unwrap_or(Value::Null);
    let model = str_at(&meta, "lastUsedModel").map(str::to_owned);
    let mut b = Builder {
        messages: vec![],
        ts: None,
    };
    for id in &order {
        let m = &json[id];
        let summary = m
            .get("providerOptions")
            .and_then(|p| p.get("cursor"))
            .and_then(|c| c.get("isSummary"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if summary {
            continue;
        }
        let role = str_at(m, "role").unwrap_or_default();
        for item in content_items(m) {
            let text = || str_at(&item, "text").unwrap_or_default();
            match (role, str_at(&item, "type")) {
                ("user", Some("text")) => b.user(text()),
                ("assistant", Some("text")) => b.prose(text()),
                ("assistant", Some("reasoning")) => {
                    b.push(Role::Agent, text().trim().to_owned(), None, vec![])
                }
                ("assistant", Some("tool-call")) => b.tool(
                    str_at(&item, "toolName").unwrap_or("tool"),
                    item.get("args")
                        .or(item.get("input"))
                        .unwrap_or(&Value::Null),
                ),
                ("tool", Some("tool-result")) => match item.get("result").or(item.get("output")) {
                    Some(Value::String(s)) => b.result(s),
                    Some(Value::Null) | None => {}
                    Some(other) => b.result(&other.to_string()),
                },
                _ => {} // system prompts, images, files
            }
        }
    }
    let given = !b.messages.is_empty() && str_at(&meta, "agentId").is_some();
    errors.report(Lost::unless(given), out);
    if b.messages.is_empty() {
        return;
    }
    for m in &mut b.messages {
        if m.role != Role::User {
            m.model = model.clone();
        }
    }
    let dir_name = file.path.parent().map(name_of).unwrap_or_default();
    let id = str_at(&meta, "agentId")
        .map(str::to_owned)
        .unwrap_or(dir_name);
    let latest = roots.iter().filter_map(|r| r.ms).max();
    let fallback = mtime(&file.path);
    let started = ms(meta.get("createdAt"))
        .or(roots
            .iter()
            .find_map(|r| r.ms)
            .and_then(|t| ms(Some(&Value::from(t)))))
        .unwrap_or(fallback);
    let updated = latest
        .and_then(|t| ms(Some(&Value::from(t))))
        .unwrap_or(started)
        .max(started);
    let workspace = roots.iter().rev().find_map(|r| r.workspace.as_deref());
    out.session(Session {
        key: SessionKey {
            harness: HarnessId::Cur,
            id,
        },
        synthetic_id: false,
        store: file.store,
        source_path: file.path.clone(),
        project: workspace.and_then(uri_path),
        title: str_at(&meta, "name").map(str::to_owned),
        branch: None,
        models: by_use(&model.into_iter().collect::<Vec<_>>()),
        started,
        updated,
        kind: SessionKind::Main,
        parent: None,
        forked_from: None,
        imported_from: None,
        resume_off: None,
        messages: b.messages,
    });
}
