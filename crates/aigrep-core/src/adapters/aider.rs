//! Aider (`aid`): one append-only `.aider.chat.history.md` per project (the git root, or the cwd
//! without git), found by walking the configured project roots. One session per
//! `# aider chat started at` header; Aider records no ids, so they are synthetic.
//!
//! See `.scratch/aigrep/research/harness-store-aider.md`. Lines are `#### ` (user), `> ` (aider's
//! own output: tool) or anything else (the LLM's reply: agent, with fences as code and edit
//! blocks as diff). Almost every line ends in a two-space Markdown hard break, and native Windows
//! writes CRLF; both are stripped.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Local, NaiveDateTime, TimeZone, Utc};

use super::common::{by_use, mtime, split_fences, ParseErrors};
use super::{Adapter, AdapterWarning, Listing, Lost, Sink, StoreFile};
use crate::model::{
    AdapterInfo, Family, HarnessId, Message, ResumeSpec, Role, Session, SessionKey, SessionKind,
    StoreDesc, Support,
};
use crate::{config, Env};

pub struct Aider;

const FILE_NAME: &str = ".aider.chat.history.md";
const HEADER: &str = "# aider chat started at ";
/// How deep below a project root a history file is looked for.
const MAX_DEPTH: usize = 6;
/// Folders never walked (besides hidden ones): dependency and build trees.
const SKIP: &[&str] = &["node_modules", "target", "vendor", "__pycache__", "Library"];

static INFO: AdapterInfo = AdapterInfo {
    id: HarnessId::Aid,
    name: "Aider",
    family: Family::Oss,
    support: Support::Partial,
    stores: &[StoreDesc {
        id: "project",
        label: "<project>/.aider.chat.history.md under the project roots",
        priority: 1,
        resume: ResumeSpec::Command {
            // Restores the whole file (every session of the project), flattened.
            template: "aider --restore-chat-history --chat-history-file {source_path}",
            from_project: true,
        },
    }],
};

impl Adapter for Aider {
    fn info(&self) -> &'static AdapterInfo {
        &INFO
    }

    fn discover(&self, env: &Env, listing: &Listing) -> Vec<StoreFile> {
        let mut seen_roots = BTreeSet::new();
        let mut seen = BTreeSet::new();
        let mut out = vec![];
        let config = config::Config::try_read(env).unwrap_or_else(|| {
            listing.settings_unread();
            config::Config::default()
        });
        for root in config.project_roots(env) {
            // `~/code` and `~/Code` are one folder on case-insensitive file systems.
            if !root.is_dir() || !seen_roots.insert(identity(&root)) {
                continue;
            }
            let mut found = vec![];
            walk(listing, &root, 0, &mut found);
            for path in found {
                if seen.insert(identity(&path)) {
                    out.push(StoreFile::file(path, "project"));
                }
            }
        }
        out
    }

    fn read(&self, file: &StoreFile, _env: &Env, out: &mut dyn Sink) {
        let bytes = match fs::read(&file.path) {
            Ok(b) => b,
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
        let text = String::from_utf8_lossy(&bytes);
        let mut errors = ParseErrors::default();
        let name = display_name(&file.path);
        let blocks = split_sessions(&text, &name, &mut errors);
        if blocks.is_empty() {
            // Not an Aider history (an empty file is just a fresh one).
            if !text.trim().is_empty() {
                out.warning(
                    AdapterWarning::UnknownSchema {
                        version: "no session header".to_owned(),
                    },
                    Lost::Unknown,
                );
            }
            return;
        }
        // A session whose header can't be read is left out. Other text before the first header
        // belongs to none.
        let undated = blocks.iter().any(|b| b.time.is_none());
        let mut before = text.lines().take_while(|l| header(l).is_none());
        let garbled = undated || before.any(|l| l.starts_with(HEADER));
        let project = file.path.parent().map(Path::to_path_buf);
        let hash = blake3::hash(file.path.to_string_lossy().as_bytes()).to_hex();
        let end = mtime(&file.path);
        let mut same_time = 0;
        let mut prev: Option<NaiveDateTime> = None;
        let count = blocks.len();
        for (i, block) in blocks.into_iter().enumerate() {
            let Some(naive) = block.time else { continue };
            same_time = if prev == Some(naive) {
                same_time + 1
            } else {
                1
            };
            prev = Some(naive);
            let Some(transcript) = parse_session(&block.lines, project.as_deref()) else {
                continue;
            };
            let mut id = format!("{}-{}", &hash[..8], naive.format("%Y%m%dT%H%M%S"));
            if same_time > 1 {
                id.push_str(&format!("-{same_time}"));
            }
            let started = local_to_utc(naive);
            // No end time is recorded; the file's mtime is the last session's last write.
            let updated = if i + 1 == count {
                end.max(started)
            } else {
                started
            };
            out.session(Session {
                key: SessionKey {
                    harness: HarnessId::Aid,
                    id,
                },
                synthetic_id: true,
                store: "project",
                source_path: file.path.clone(),
                project: project.clone(),
                title: None,
                branch: None,
                models: transcript.models,
                started,
                updated,
                kind: SessionKind::Main,
                parent: None,
                forked_from: None,
                imported_from: None,
                resume_off: None,
                messages: transcript.messages,
            });
        }
        errors.report(Lost::unless(!garbled), out);
    }
}

/// What identifies a file or folder, so one reached twice is listed once.
fn identity(path: &Path) -> String {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if let Ok(m) = fs::metadata(path) {
            return format!("{}:{}", m.dev(), m.ino());
        }
    }
    let canon = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    if cfg!(windows) {
        canon.to_string_lossy().to_lowercase()
    } else {
        canon.to_string_lossy().into_owned()
    }
}

/// History files under `dir`, in name order. Hidden, dependency and symlinked folders are skipped.
fn walk(listing: &Listing, dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    for entry in listing.entries(dir) {
        let name = entry.file_name().unwrap_or_default().to_string_lossy();
        let Ok(kind) = fs::symlink_metadata(&entry).map(|m| m.file_type()) else {
            continue;
        };
        if kind.is_dir() {
            if depth < MAX_DEPTH && !name.starts_with('.') && !SKIP.contains(&name.as_ref()) {
                walk(listing, &entry, depth + 1, out);
            }
        } else if name == FILE_NAME && entry.is_file() {
            out.push(entry);
        }
    }
}

/// `<project folder>/.aider.chat.history.md`, for warnings (stable, no absolute path).
fn display_name(path: &Path) -> String {
    let parent = path
        .parent()
        .and_then(Path::file_name)
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    format!("{parent}/{FILE_NAME}")
}

/// Header time is local naive time: read it in the machine's zone.
fn local_to_utc(naive: NaiveDateTime) -> DateTime<Utc> {
    Local
        .from_local_datetime(&naive)
        .earliest()
        .map(|t| t.with_timezone(&Utc))
        .unwrap_or_else(|| Utc.from_utc_datetime(&naive))
}

struct Block<'a> {
    /// `None`: the header's time is invalid and the session is skipped.
    time: Option<NaiveDateTime>,
    lines: Vec<&'a str>,
}

/// The session header's time text, when `line` is exactly a header.
fn header(line: &str) -> Option<&str> {
    let ts = line.strip_prefix(HEADER)?.trim_end();
    let b = ts.as_bytes();
    let shape = b.len() == 19
        && b.iter().enumerate().all(|(i, c)| match i {
            4 | 7 => *c == b'-',
            10 => *c == b' ',
            13 | 16 => *c == b':',
            _ => c.is_ascii_digit(),
        });
    shape.then_some(ts)
}

/// Splits the file on session headers. Lines are stripped of `\r` and trailing spaces; a last
/// line without a newline is still being written and left for the next pass.
fn split_sessions<'a>(text: &'a str, name: &str, errors: &mut ParseErrors) -> Vec<Block<'a>> {
    let complete = match text.rfind('\n') {
        Some(end) => &text[..end],
        None => "",
    };
    let mut blocks: Vec<Block> = vec![];
    let mut stray = false;
    for (n, raw) in complete.split('\n').enumerate() {
        let line = raw.trim_end();
        if let Some(ts) = header(line) {
            let time = NaiveDateTime::parse_from_str(ts, "%Y-%m-%d %H:%M:%S").ok();
            if time.is_none() {
                errors.add(|| format!("{name}: line {}: invalid session time {ts}", n + 1));
            }
            blocks.push(Block {
                time,
                lines: vec![],
            });
        } else if let Some(block) = blocks.last_mut() {
            block.lines.push(line);
        } else if !line.is_empty() && !stray {
            stray = true;
            errors.add(|| {
                format!(
                    "{name}: line {}: text before the first session header",
                    n + 1
                )
            });
        }
    }
    blocks
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    User,
    Tool,
    Agent,
}

fn kind(line: &str) -> Option<(Kind, &str)> {
    if line == "####" {
        Some((Kind::User, ""))
    } else if let Some(rest) = line.strip_prefix("#### ") {
        Some((Kind::User, rest))
    } else if line == ">" {
        Some((Kind::Tool, ""))
    } else if let Some(rest) = line.strip_prefix("> ") {
        Some((Kind::Tool, rest))
    } else if line.is_empty() {
        None
    } else {
        Some((Kind::Agent, line))
    }
}

struct Transcript {
    messages: Vec<Message>,
    models: Vec<String>,
}

struct Builder<'p> {
    project: Option<&'p Path>,
    messages: Vec<Message>,
    model: Option<String>,
    announced: Vec<String>,
    uses: Vec<String>,
}

impl Builder<'_> {
    fn push(&mut self, role: Role, text: String, lang: Option<String>, files: Vec<PathBuf>) {
        if text.trim().is_empty() {
            return;
        }
        let model = matches!(role, Role::Agent | Role::Code | Role::Diff)
            .then(|| self.model.clone())
            .flatten();
        if let Some(m) = &model {
            self.uses.push(m.clone());
        }
        self.messages.push(Message {
            idx: self.messages.len() as u32,
            role,
            ts: None,
            model,
            text,
            lang,
            files,
        });
    }

    /// One prompt: `/run X` and `!X` are shell commands.
    fn user(&mut self, lines: &[&str]) {
        let text = lines.join("\n");
        let text = text.trim();
        match text
            .strip_prefix("/run ")
            .or_else(|| text.strip_prefix('!'))
        {
            Some(cmd) => self.push(Role::Shell, cmd.trim().to_owned(), None, vec![]),
            None => self.push(Role::User, text.to_owned(), None, vec![]),
        }
    }

    /// Aider's own output. `Running X` (a command the LLM suggested) is a shell message.
    fn tool(&mut self, lines: &[&str]) {
        let mut buf: Vec<&str> = vec![];
        let mut files = vec![];
        for line in lines {
            if let Some(cmd) = line.strip_prefix("Running ") {
                self.flush_tool(&mut buf, &mut files);
                self.push(Role::Shell, cmd.to_owned(), None, vec![]);
                continue;
            }
            if let Some(model) = announced_model(line) {
                self.model = Some(model.to_owned());
                if !self.announced.iter().any(|m| m == model) {
                    self.announced.push(model.to_owned());
                }
            }
            if let Some(path) = line.strip_prefix("Applied edit to ") {
                let path = Path::new(path.trim());
                files.push(match self.project {
                    Some(p) => p.join(path),
                    None => path.to_path_buf(),
                });
            }
            buf.push(line);
        }
        self.flush_tool(&mut buf, &mut files);
    }

    fn flush_tool(&mut self, buf: &mut Vec<&str>, files: &mut Vec<PathBuf>) {
        let text = buf.join("\n").trim().to_owned();
        self.push(Role::Tool, text, None, std::mem::take(files));
        buf.clear();
    }

    /// The LLM's reply: prose, fenced code, and edit blocks (SEARCH/REPLACE or udiff) as diffs.
    fn agent(&mut self, lines: &[&str]) {
        for (role, lang, text) in split_fences(&lines.join("\n")) {
            let is_diff = role == Role::Code
                && (lang.as_deref() == Some("diff") || text.contains("<<<<<<< SEARCH"));
            let role = if is_diff { Role::Diff } else { role };
            self.push(role, text, lang, vec![]);
        }
    }
}

/// `Model: X with …` / `Main model: X with …` announcements.
fn announced_model(line: &str) -> Option<&str> {
    let rest = line
        .strip_prefix("Main model: ")
        .or_else(|| line.strip_prefix("Model: "))?;
    rest.split_whitespace().next()
}

/// Groups a session's lines into messages. `None` when it holds no prompt and no reply (aider
/// writes extra headers on restarts).
fn parse_session(lines: &[&str], project: Option<&Path>) -> Option<Transcript> {
    let mut b = Builder {
        project,
        messages: vec![],
        model: None,
        announced: vec![],
        uses: vec![],
    };
    let mut current: Option<Kind> = None;
    let mut buf: Vec<&str> = vec![];
    let flush = |b: &mut Builder, kind: Option<Kind>, buf: &mut Vec<&str>| {
        match kind {
            Some(Kind::User) => b.user(buf),
            Some(Kind::Tool) => b.tool(buf),
            Some(Kind::Agent) => b.agent(buf),
            None => {}
        }
        buf.clear();
    };
    // Like Aider's own reader, lines are classified one by one, fences or not: an interrupted
    // reply can leave a fence open, which must not swallow the prompts after it.
    for line in lines {
        match kind(line) {
            // A blank line ends a prompt; tool output and replies run on across blank lines.
            None => match current {
                Some(Kind::User) => {
                    flush(&mut b, current, &mut buf);
                    current = None;
                }
                Some(Kind::Agent) => buf.push(line),
                _ => {}
            },
            Some((k, rest)) => {
                if current != Some(k) {
                    flush(&mut b, current, &mut buf);
                    current = Some(k);
                }
                buf.push(rest);
            }
        }
    }
    flush(&mut b, current, &mut buf);
    let talked = b.messages.iter().any(|m| !matches!(m.role, Role::Tool));
    if !talked {
        return None;
    }
    let mut models = by_use(&b.uses);
    for m in b.announced {
        if !models.contains(&m) {
            models.push(m);
        }
    }
    Some(Transcript {
        messages: b.messages,
        models,
    })
}
