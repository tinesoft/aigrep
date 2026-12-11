//! The headless CLI: plain-text results, grouped like the Results layout.

use std::io::{self, Write};

use aigrep_core::adapters::registry;
use aigrep_core::{HitResult, SearchResults, SessionKind, SessionResult};
use chrono::Local;

/// Longest snippet printed for one hit, in chars.
const SNIPPET: usize = 120;

pub fn print_results(results: &SearchResults, out: &mut impl Write) -> io::Result<()> {
    if results.hit_count == 0 {
        return writeln!(out, "0 hits");
    }
    for group in &results.groups {
        let name = registry()
            .iter()
            .find(|a| Some(a.info().id) == group.harness)
            .map_or("", |a| a.info().name);
        writeln!(
            out,
            "{} · {name} · {} · {}",
            group.label,
            count(group.hit_count, "hit"),
            count(group.sessions.len(), "session")
        )?;
        for session in &group.sessions {
            print_session(session, out)?;
        }
    }
    writeln!(
        out,
        "\n{} · {}",
        count(results.hit_count, "hit"),
        count(results.session_count, "session")
    )
}

fn print_session(s: &SessionResult, out: &mut impl Write) -> io::Result<()> {
    let meta = &s.session;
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
    line += &format!("  {}  {}", short(&meta.key.id), count(s.hits.len(), "hit"));
    if let (SessionKind::Subagent, Some(parent)) = (meta.kind, &meta.parent) {
        line += &format!("  ↳ subagent of {}", short(&parent.id));
    }
    writeln!(out, "{line}")?;
    for hit in &s.hits {
        writeln!(out, "    {} {}", hit.role.glyph(), snippet(hit))?;
    }
    Ok(())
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
