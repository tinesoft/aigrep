//! The Sources list: one row per registered adapter, with what the index holds for it and the
//! warnings its last reads left.

use std::collections::HashMap;
use std::fmt::{self, Write as _};

use chrono::{DateTime, TimeZone, Utc};
use rusqlite::Connection;
use serde_json::{json, Value};

use crate::adapters::{Adapter, AdapterWarning};
use crate::format::{ago, bytes};
use crate::model::{AdapterInfo, HarnessId, ResumeSpec, Support};
use crate::Result;

/// One harness as Sources shows it.
#[derive(Debug, Clone)]
pub struct Source {
    pub info: &'static AdapterInfo,
    /// Visible sessions.
    pub sessions: usize,
    /// Removed sessions among them.
    pub removed: usize,
    /// Store files found on this machine.
    pub files: usize,
    /// Summed size of those files.
    pub bytes: u64,
    /// When its stores were last checked; `None` when none was found.
    pub indexed: Option<DateTime<Utc>>,
    /// Aggregated: one entry per kind of problem (counts summed, schemas and paths distinct).
    pub warnings: Vec<AdapterWarning>,
}

impl Source {
    /// Whether any store of this harness exists on this machine.
    pub fn found(&self) -> bool {
        self.files > 0
    }

    /// The labels of its stores, highest priority first.
    pub fn store_labels(&self) -> Vec<&'static str> {
        let mut stores: Vec<_> = self.info.stores.iter().collect();
        stores.sort_by_key(|s| std::cmp::Reverse(s.priority));
        stores.into_iter().map(|s| s.label).collect()
    }

    /// How a session resumes, with placeholders spelled out, or why it can't:
    /// `Ok("claude --resume <session-id> · from the project folder only")`,
    /// `Err("no resume by id · …")`. A harness whose stores differ gives the command plus the
    /// reason the other stores can't.
    pub fn resume(&self) -> std::result::Result<String, String> {
        let mut stores: Vec<_> = self.info.stores.iter().collect();
        stores.sort_by_key(|s| std::cmp::Reverse(s.priority));
        let command = stores.iter().find_map(|s| match &s.resume {
            ResumeSpec::Command {
                template,
                from_project,
            } => Some((*template, *from_project)),
            ResumeSpec::Unavailable { .. } => None,
        });
        let mut reasons: Vec<&str> = vec![];
        for s in &stores {
            if let ResumeSpec::Unavailable { reason } = s.resume {
                if !reasons.contains(&reason) {
                    reasons.push(reason);
                }
            }
        }
        match command {
            Some((template, from_project)) => {
                let mut line = template
                    .replace("{id}", "<session-id>")
                    .replace("{project}", "<project>")
                    .replace("{source_path}", "<history file>");
                if from_project {
                    line += " · from the project folder only";
                }
                for r in reasons {
                    line += " · ";
                    line += r;
                }
                Ok(line)
            }
            None => Err(reasons.join(" · ")),
        }
    }

    /// A note on the harness, where the adapter table has one.
    pub fn note(&self) -> Option<&'static str> {
        note(self.info.id)
    }

    /// Whether its stores were found, and read without warnings.
    pub fn status(&self) -> Status {
        if !self.found() {
            Status::NotFound
        } else if !self.warnings.is_empty() {
            Status::Warning
        } else {
            Status::Ok
        }
    }

    /// The harness as one JSON record (a line of `aigrep sources --json`).
    pub fn to_json(&self) -> Value {
        let stores: Vec<Value> = self
            .info
            .stores
            .iter()
            .map(|st| {
                let (resume, reason) = match &st.resume {
                    ResumeSpec::Command { template, .. } => (Some(*template), None),
                    ResumeSpec::Unavailable { reason } => (None, Some(*reason)),
                };
                json!({
                    "id": st.id,
                    "label": st.label,
                    "priority": st.priority,
                    "resume": resume,
                    "resume_unavailable": reason,
                })
            })
            .collect();
        let warnings: Vec<Value> = self.warnings.iter().map(warning_json).collect();
        let (resume, why) = match self.resume() {
            Ok(cmd) => (Some(cmd), None),
            Err(why) => (None, Some(why)),
        };
        json!({
            "harness": self.info.id,
            "name": self.info.name,
            "family": self.info.family.name(),
            "support": self.info.support.name(),
            "stores": stores,
            "resume": resume,
            "resume_unavailable": why,
            "note": self.note(),
            "found": self.found(),
            "sessions": self.sessions,
            "removed": self.removed,
            "files": self.files,
            "bytes": self.bytes,
            "indexed": self.indexed,
            "status": self.status().name(),
            "warnings": warnings,
        })
    }
}

/// A harness's state in Sources.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Its stores were found and read without warnings.
    Ok,
    /// Its stores were found, but their last read left warnings.
    Warning,
    /// None of its stores exists on this machine.
    NotFound,
}

impl Status {
    /// `ok`, `warning` or `not found`.
    pub fn name(self) -> &'static str {
        match self {
            Status::Ok => "ok",
            Status::Warning => "warning",
            Status::NotFound => "not found",
        }
    }
}

/// The text `aigrep sources` prints: one block per harness (a summary line, then its store,
/// resume, note and warnings) and a total line.
pub fn table(sources: &[Source], now: DateTime<Utc>) -> String {
    let mut out = String::new();
    for s in sources {
        let head = format!(
            "{}  {:<17} {:<13}",
            s.info.id.code(),
            s.info.name,
            s.info.support.name()
        );
        let removed = match s.removed {
            0 => String::new(),
            n => format!(", {n} removed"),
        };
        let status = match s.status() {
            Status::NotFound => None,
            Status::Ok => Some("✓ ok"),
            Status::Warning => Some("⚠ adapter"),
        };
        match status {
            Some(status) => {
                let indexed = s.indexed.map_or_else(|| "—".into(), |t| ago(now, t));
                let _ = writeln!(
                    out,
                    "{head} {}{removed}  ·  {}  ·  indexed {indexed}  ·  {status}",
                    count(s.sessions, "session"),
                    bytes(s.bytes)
                );
            }
            None => {
                let _ = write!(out, "{head} {}", Status::NotFound.name());
                let _ = match s.removed {
                    0 => writeln!(out),
                    n => writeln!(out, "  ·  {} kept", count(n, "removed session")),
                };
            }
        }
        let _ = writeln!(out, "     store   {}", s.store_labels().join(" · "));
        let _ = match s.resume() {
            Ok(cmd) => writeln!(out, "     resume  {cmd}"),
            Err(why) => writeln!(out, "     resume  not available — {why}"),
        };
        if let Some(note) = s.note() {
            let _ = writeln!(out, "     note    {note}");
        }
        for w in &s.warnings {
            let _ = writeln!(out, "     ⚠ {w}");
        }
    }
    let found = sources.iter().filter(|s| s.found()).count();
    let sessions: usize = sources.iter().map(|s| s.sessions).sum();
    let removed = match sources.iter().map(|s| s.removed).sum::<usize>() {
        0 => String::new(),
        n => format!(", {n} removed"),
    };
    let _ = writeln!(
        out,
        "\n{} harness{} · {found} found · {}{removed}",
        sources.len(),
        if sources.len() == 1 { "" } else { "es" },
        count(sessions, "session")
    );
    out
}

fn count(n: usize, noun: &str) -> String {
    format!("{n} {noun}{}", if n == 1 { "" } else { "s" })
}

fn warning_json(w: &AdapterWarning) -> Value {
    let mut v = match w {
        AdapterWarning::UnknownSchema { version } => json!({ "version": version }),
        AdapterWarning::Encrypted { count } => json!({ "count": count }),
        AdapterWarning::ParseErrors { count, first } => json!({ "count": count, "first": first }),
        AdapterWarning::StoreUnreadable { path, why } => json!({ "path": path, "why": why }),
    };
    v["kind"] = json!(w.kind());
    v["text"] = json!(w.to_string());
    v
}

/// What a support level extracts.
pub fn reads(support: Support) -> &'static str {
    match support {
        Support::Full => "messages, tool calls, diffs, shell commands, model, cwd, git branch",
        Support::Partial => "messages and diffs · tool calls are summarised, some fields missing",
        Support::Experimental => "messages only · format may change between releases",
    }
}

/// The adapter table's notes (the plan's *Sources notes*).
pub fn note(h: HarnessId) -> Option<&'static str> {
    Some(match h {
        HarnessId::Cur => "now the Grok Build desktop app · its stores did not move",
        HarnessId::Dvn => {
            "Devin Desktop (formerly Windsurf) and Devin CLI · retired Cascade chats are not read"
        }
        HarnessId::Aid => "resume restores the whole history file, not one session",
        HarnessId::Agy => "legacy encrypted .pb conversations are counted, never decrypted",
        _ => return None,
    })
}

impl fmt::Display for AdapterWarning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = |n: u32| if n == 1 { "" } else { "s" };
        match self {
            AdapterWarning::UnknownSchema { version } => write!(f, "unknown format · {version}"),
            AdapterWarning::Encrypted { count } => {
                write!(f, "{count} encrypted file{} · not indexed", s(*count))
            }
            AdapterWarning::ParseErrors { count, first } => {
                write!(f, "{count} unreadable record{} · first: {first}", s(*count))
            }
            AdapterWarning::StoreUnreadable { path, why } => {
                write!(f, "can't read {} · {why}", path.display())
            }
        }
    }
}

/// Merges warnings: encrypted and parse-error counts are summed (the first `first` kept),
/// unknown schemas and unreadable stores are kept once each. Order: encrypted, unknown schema,
/// parse errors, unreadable.
pub(crate) fn aggregate(warnings: impl IntoIterator<Item = AdapterWarning>) -> Vec<AdapterWarning> {
    let mut encrypted = 0;
    let mut schemas: Vec<String> = vec![];
    let mut parse: Option<(u32, String)> = None;
    let mut unreadable: Vec<AdapterWarning> = vec![];
    for w in warnings {
        match w {
            AdapterWarning::Encrypted { count } => encrypted += count,
            AdapterWarning::UnknownSchema { version } => {
                if !schemas.contains(&version) {
                    schemas.push(version);
                }
            }
            AdapterWarning::ParseErrors { count, first } => match &mut parse {
                Some((n, _)) => *n += count,
                None => parse = Some((count, first)),
            },
            w @ AdapterWarning::StoreUnreadable { .. } => {
                if !unreadable.contains(&w) {
                    unreadable.push(w);
                }
            }
        }
    }
    let mut out = vec![];
    if encrypted > 0 {
        out.push(AdapterWarning::Encrypted { count: encrypted });
    }
    out.extend(
        schemas
            .into_iter()
            .map(|version| AdapterWarning::UnknownSchema { version }),
    );
    if let Some((count, first)) = parse {
        out.push(AdapterWarning::ParseErrors { count, first });
    }
    out.extend(unreadable);
    out
}

pub(crate) fn sources(conn: &Connection, adapters: &[&dyn Adapter]) -> Result<Vec<Source>> {
    let mut sessions: HashMap<String, usize> = HashMap::new();
    let mut stmt =
        conn.prepare("SELECT harness, COUNT(*) FROM sessions WHERE visible = 1 GROUP BY harness")?;
    for row in stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? {
        let (h, n) = row?;
        sessions.insert(h, n as usize);
    }
    let mut removed: HashMap<String, usize> = HashMap::new();
    let mut stmt =
        conn.prepare("SELECT harness, COUNT(*) FROM sessions WHERE removed = 1 GROUP BY harness")?;
    for row in stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? {
        let (h, n) = row?;
        removed.insert(h, n as usize);
    }
    let mut scanned: HashMap<String, i64> = HashMap::new();
    let mut stmt = conn.prepare("SELECT harness, scanned FROM harness_scans")?;
    for row in stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? {
        let (h, t) = row?;
        scanned.insert(h, t);
    }
    let mut files: HashMap<String, (usize, u64, Vec<AdapterWarning>)> = HashMap::new();
    let mut stmt = conn.prepare(
        "SELECT harness, size, warnings FROM store_files WHERE gone = 0 ORDER BY harness, path",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, i64>(1)?,
            r.get::<_, String>(2)?,
        ))
    })?;
    for row in rows {
        let (h, size, warnings) = row?;
        let entry = files.entry(h).or_default();
        entry.0 += 1;
        entry.1 += size.max(0) as u64;
        entry
            .2
            .extend(serde_json::from_str::<Vec<AdapterWarning>>(&warnings).unwrap_or_default());
    }
    Ok(adapters
        .iter()
        .map(|a| {
            let info = a.info();
            let code = info.id.code();
            let (n_files, bytes, warnings) = files.remove(code).unwrap_or_default();
            let indexed = (n_files > 0)
                .then(|| scanned.get(code))
                .flatten()
                .and_then(|ms| Utc.timestamp_millis_opt(*ms).single());
            Source {
                info,
                sessions: sessions.get(code).copied().unwrap_or(0),
                removed: removed.get(code).copied().unwrap_or(0),
                files: n_files,
                bytes,
                indexed,
                warnings: aggregate(warnings),
            }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encrypted_counts_are_summed_and_schemas_kept_once() {
        let w = aggregate([
            AdapterWarning::Encrypted { count: 1 },
            AdapterWarning::UnknownSchema {
                version: "v9".into(),
            },
            AdapterWarning::Encrypted { count: 1 },
            AdapterWarning::UnknownSchema {
                version: "v9".into(),
            },
            AdapterWarning::ParseErrors {
                count: 2,
                first: "a".into(),
            },
            AdapterWarning::ParseErrors {
                count: 1,
                first: "b".into(),
            },
        ]);
        assert_eq!(
            w,
            vec![
                AdapterWarning::Encrypted { count: 2 },
                AdapterWarning::UnknownSchema {
                    version: "v9".into()
                },
                AdapterWarning::ParseErrors {
                    count: 3,
                    first: "a".into()
                },
            ]
        );
    }
}
