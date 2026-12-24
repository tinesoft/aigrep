//! The headless CLI: plain-text results grouped like the Results layout, or JSON lines.

use std::io::{self, Write};

use aigrep_core::semantic::SemanticStatus;
use aigrep_core::{HarnessId, HitMessage, Search, SessionKind, SessionSummary, Source};
use chrono::{DateTime, Local, Utc};
use serde_json::{json, Value};

/// Longest snippet printed for one hit, in chars.
const SNIPPET: usize = 120;

pub fn print_results(results: &Search, out: &mut impl Write) -> io::Result<()> {
    if results.hit_count == 0 {
        return writeln!(out, "0 hits");
    }
    for group in &results.groups {
        let name = group.harness.map_or("", HarnessId::name);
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
                count(s.hits.len(), "hit") + &notes(&s.session)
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

/// One JSON line per hit, with the session's fields. A `semantic` search adds each hit's
/// `similarity` (0–1, `null` for a message matched only by its words that has no vector).
pub fn print_json(results: &Search, semantic: bool, out: &mut impl Write) -> io::Result<()> {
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
                if semantic {
                    fields.insert("similarity".into(), json!(hit.hit.similarity));
                }
                fields.insert("relevance".into(), json!(s.relevance));
                writeln!(out, "{line}")?;
            }
        }
    }
    Ok(())
}

/// Sessions grouped by harness, as plain text (`aigrep --file`).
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
            harness.name(),
            count(group.len(), "session")
        )?;
        for s in group {
            writeln!(out, "{}{}", session_line(s), notes(s))?;
        }
    }
    writeln!(out, "\n{}", count(sessions.len(), "session"))
}

/// One JSON line per session (`aigrep --file --json`).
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
        "removed": s.removed,
    })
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

/// Which session started it, and whether it is a removed one.
fn notes(meta: &SessionSummary) -> String {
    let mut notes = match (meta.kind, &meta.parent) {
        (SessionKind::Subagent, Some(parent)) => format!("  ↳ subagent of {}", short(&parent.id)),
        _ => String::new(),
    };
    if meta.removed {
        notes += "  removed";
    }
    notes
}

pub(crate) fn count(n: usize, noun: &str) -> String {
    format!("{n} {noun}{}", if n == 1 { "" } else { "s" })
}

fn short(id: &str) -> &str {
    id.char_indices().nth(8).map_or(id, |(at, _)| &id[..at])
}

/// The line holding the first match, whitespace collapsed, cut to `SNIPPET` chars around it.
fn snippet(hit: &HitMessage) -> String {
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

/// One block per harness, then a total line.
pub fn print_sources(
    sources: &[Source],
    now: DateTime<Utc>,
    out: &mut impl Write,
) -> io::Result<()> {
    out.write_all(aigrep_core::sources_table(sources, now).as_bytes())
}

/// One JSON line per harness, each with the index-wide `semantic` object (`null` while semantic
/// search is off).
pub fn print_sources_json(
    sources: &[Source],
    semantic: Option<&SemanticStatus>,
    out: &mut impl Write,
) -> io::Result<()> {
    let semantic = semantic.map(|s| {
        json!({
            "model": s.model,
            // A share from 0 to 1, to 4 decimals.
            "coverage": (s.coverage() * 1e4).round() / 1e4,
            "bytes": s.bytes,
        })
    });
    for s in sources {
        let mut line = s.to_json();
        line.as_object_mut()
            .expect("an object")
            .insert("semantic".into(), json!(semantic));
        writeln!(out, "{line}")?;
    }
    Ok(())
}
