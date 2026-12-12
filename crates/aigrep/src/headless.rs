//! The headless CLI: plain-text results grouped like the Results layout, or JSON lines.

use std::io::{self, Write};

use aigrep_core::adapters::{registry, AdapterWarning};
use aigrep_core::{
    HarnessId, HitResult, ResumeSpec, SearchResults, SessionKind, SessionSummary, Source, Support,
};
use chrono::{DateTime, Local, Utc};
use serde_json::{json, Value};

/// Longest snippet printed for one hit, in chars.
const SNIPPET: usize = 120;

pub fn print_results(results: &SearchResults, out: &mut impl Write) -> io::Result<()> {
    if results.hit_count == 0 {
        return writeln!(out, "0 hits");
    }
    for group in &results.groups {
        let name = group.harness.map_or("", harness_name);
        writeln!(
            out,
            "{} · {name} · {} · {}",
            group.label,
            count(group.hit_count, "hit"),
            count(group.sessions.len(), "session")
        )?;
        for s in &group.sessions {
            writeln!(
                out,
                "{}  {}",
                session_line(&s.session),
                count(s.hits.len(), "hit") + &subagent_note(&s.session)
            )?;
            for hit in &s.hits {
                writeln!(out, "    {} {}", hit.role.glyph(), snippet(hit))?;
            }
        }
    }
    writeln!(
        out,
        "\n{} · {}",
        count(results.hit_count, "hit"),
        count(results.session_count, "session")
    )
}

/// One JSON line per hit, with the session's fields.
pub fn print_json(results: &SearchResults, out: &mut impl Write) -> io::Result<()> {
    for group in &results.groups {
        for s in &group.sessions {
            for hit in &s.hits {
                let mut line = session_json(&s.session);
                let fields = line.as_object_mut().expect("an object");
                fields.insert("msg_idx".into(), json!(hit.hit.msg_idx));
                fields.insert("role".into(), json!(hit.role));
                fields.insert("ts".into(), json!(hit.ts));
                fields.insert("model".into(), json!(hit.model));
                fields.insert("text".into(), json!(hit.text));
                let ranges: Vec<[usize; 2]> =
                    hit.hit.ranges.iter().map(|r| [r.start, r.end]).collect();
                fields.insert("ranges".into(), json!(ranges));
                fields.insert("score".into(), json!(hit.hit.score));
                fields.insert("relevance".into(), json!(s.relevance));
                writeln!(out, "{line}")?;
            }
        }
    }
    Ok(())
}

/// Sessions grouped by harness, as plain text (`aig --file`).
pub fn print_sessions(sessions: &[SessionSummary], out: &mut impl Write) -> io::Result<()> {
    if sessions.is_empty() {
        return writeln!(out, "0 sessions");
    }
    let mut harnesses: Vec<HarnessId> = sessions.iter().map(|s| s.key.harness).collect();
    harnesses.sort();
    harnesses.dedup();
    for harness in harnesses {
        let group: Vec<_> = sessions
            .iter()
            .filter(|s| s.key.harness == harness)
            .collect();
        writeln!(
            out,
            "{} · {} · {}",
            harness.code(),
            harness_name(harness),
            count(group.len(), "session")
        )?;
        for s in group {
            writeln!(out, "{}{}", session_line(s), subagent_note(s))?;
        }
    }
    writeln!(out, "\n{}", count(sessions.len(), "session"))
}

/// One JSON line per session (`aig --file --json`).
pub fn print_sessions_json(sessions: &[SessionSummary], out: &mut impl Write) -> io::Result<()> {
    for s in sessions {
        writeln!(out, "{}", session_json(s))?;
    }
    Ok(())
}

fn session_json(s: &SessionSummary) -> Value {
    json!({
        "harness": s.key.harness,
        "id": s.key.id,
        "store": s.store,
        "source_path": s.source_path,
        "project": s.project,
        "title": s.title,
        "branch": s.branch,
        "models": s.models,
        "started": s.started,
        "updated": s.updated,
        "kind": match s.kind { SessionKind::Main => "main", SessionKind::Subagent => "subagent" },
        "parent": s.parent.as_ref().map(|p| &p.id),
    })
}

fn harness_name(id: HarnessId) -> &'static str {
    registry()
        .iter()
        .find(|a| a.info().id == id)
        .map_or("", |a| a.info().name)
}

/// `  <updated>  <project>  ⎇ <branch>  <short id>`
fn session_line(meta: &SessionSummary) -> String {
    let mut line = format!(
        "  {}  {}",
        meta.updated.with_timezone(&Local).format("%Y-%m-%d %H:%M"),
        meta.project
            .as_ref()
            .map_or("(no project)".into(), |p| p.display().to_string()),
    );
    if let Some(branch) = &meta.branch {
        line += &format!("  ⎇ {branch}");
    }
    line + "  " + short(&meta.key.id)
}

fn subagent_note(meta: &SessionSummary) -> String {
    match (meta.kind, &meta.parent) {
        (SessionKind::Subagent, Some(parent)) => format!("  ↳ subagent of {}", short(&parent.id)),
        _ => String::new(),
    }
}

fn count(n: usize, noun: &str) -> String {
    format!("{n} {noun}{}", if n == 1 { "" } else { "s" })
}

fn short(id: &str) -> &str {
    id.char_indices().nth(8).map_or(id, |(at, _)| &id[..at])
}

/// The line holding the first match, whitespace collapsed, cut to `SNIPPET` chars around it.
fn snippet(hit: &HitResult) -> String {
    let at = hit.hit.ranges.first().map_or(0, |r| r.start);
    let line_start = hit.text[..at].rfind('\n').map_or(0, |i| i + 1);
    let line_end = hit.text[at..].find('\n').map_or(hit.text.len(), |i| at + i);
    let line = &hit.text[line_start..line_end];
    let lead = hit.text[line_start..at].chars().count();
    let chars: Vec<char> = line
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .collect();
    if chars.len() <= SNIPPET {
        return chars.into_iter().collect();
    }
    let from = lead.saturating_sub(SNIPPET / 3).min(chars.len() - SNIPPET);
    let mut text: String = chars[from..from + SNIPPET].iter().collect();
    if from > 0 {
        text.insert(0, '…');
    }
    if from + SNIPPET < chars.len() {
        text.push('…');
    }
    text
}

/// `ok`, `warning` or `not found`.
fn source_status(s: &Source) -> &'static str {
    if !s.found() {
        "not found"
    } else if !s.warnings.is_empty() {
        "warning"
    } else {
        "ok"
    }
}

fn support_name(s: Support) -> &'static str {
    match s {
        Support::Full => "full",
        Support::Partial => "partial",
        Support::Experimental => "experimental",
    }
}

/// One block per harness: a summary line, then its store, resume, note and warnings.
pub fn print_sources(
    sources: &[Source],
    now: DateTime<Utc>,
    out: &mut impl Write,
) -> io::Result<()> {
    for s in sources {
        let head = format!(
            "{}  {:<17} {:<13}",
            s.info.id.code(),
            s.info.name,
            support_name(s.info.support)
        );
        if s.found() {
            let indexed = s
                .indexed
                .map_or_else(|| "—".into(), |t| crate::ui::text::ago(now, t));
            let status = if s.warnings.is_empty() {
                "✓ ok"
            } else {
                "⚠ adapter"
            };
            writeln!(
                out,
                "{head} {}  ·  {}  ·  indexed {indexed}  ·  {status}",
                count(s.sessions, "session"),
                crate::ui::results::bytes(s.bytes)
            )?;
        } else {
            writeln!(out, "{head} not found")?;
        }
        writeln!(out, "     store   {}", s.store_labels().join(" · "))?;
        match s.resume() {
            Ok(cmd) => writeln!(out, "     resume  {cmd}")?,
            Err(why) => writeln!(out, "     resume  not available — {why}")?,
        }
        if let Some(note) = s.note() {
            writeln!(out, "     note    {note}")?;
        }
        for w in &s.warnings {
            writeln!(out, "     ⚠ {w}")?;
        }
    }
    let found = sources.iter().filter(|s| s.found()).count();
    let sessions: usize = sources.iter().map(|s| s.sessions).sum();
    writeln!(
        out,
        "\n{} harness{} · {found} found · {}",
        sources.len(),
        if sources.len() == 1 { "" } else { "es" },
        count(sessions, "session")
    )
}

/// One JSON line per harness.
pub fn print_sources_json(sources: &[Source], out: &mut impl Write) -> io::Result<()> {
    for s in sources {
        let stores: Vec<Value> = s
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
        let warnings: Vec<Value> = s.warnings.iter().map(warning_json).collect();
        let (resume, why) = match s.resume() {
            Ok(cmd) => (Some(cmd), None),
            Err(why) => (None, Some(why)),
        };
        let line = json!({
            "harness": s.info.id,
            "name": s.info.name,
            "family": s.info.family,
            "support": s.info.support,
            "stores": stores,
            "resume": resume,
            "resume_unavailable": why,
            "note": s.note(),
            "found": s.found(),
            "sessions": s.sessions,
            "files": s.files,
            "bytes": s.bytes,
            "indexed": s.indexed,
            "status": source_status(s),
            "warnings": warnings,
        });
        writeln!(out, "{line}")?;
    }
    Ok(())
}

fn warning_json(w: &AdapterWarning) -> Value {
    let mut v = match w {
        AdapterWarning::UnknownSchema { version } => {
            json!({"kind": "unknown_schema", "version": version})
        }
        AdapterWarning::Encrypted { count } => json!({"kind": "encrypted", "count": count}),
        AdapterWarning::ParseErrors { count, first } => {
            json!({"kind": "parse_errors", "count": count, "first": first})
        }
        AdapterWarning::StoreUnreadable { path, why } => {
            json!({"kind": "store_unreadable", "path": path, "why": why})
        }
    };
    v["text"] = json!(w.to_string());
    v
}
