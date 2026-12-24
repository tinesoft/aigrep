//! A session as Markdown (the export modal's `x`): one `##` heading per message, fenced shell,
//! diff and code blocks, optional YAML front matter. Redacts unless asked not to, whatever text
//! it is given. [`everything`] is the export before a rebuild, which leaves nothing out.

use std::collections::BTreeSet;
use std::ops::Range;

use chrono::{DateTime, Local, Utc};

use crate::browse::Transcript;
use crate::model::{HarnessId, Message, Role};
use crate::query::SessionSummary;
use crate::redact::redact;

/// The export modal's options, in its order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExportOptions {
    /// Tool calls, collapsed to their first line.
    pub tools: bool,
    /// Shell output (the command itself is always kept).
    pub shell_output: bool,
    /// Keep secrets redacted.
    pub redact: bool,
    /// Wrap every hit in `**…**` (prose messages only).
    pub bold_hits: bool,
    /// YAML front matter: harness, session, project, model, branch, dates.
    pub front_matter: bool,
}

impl Default for ExportOptions {
    fn default() -> Self {
        ExportOptions {
            tools: true,
            shell_output: true,
            redact: true,
            bold_hits: false,
            front_matter: false,
        }
    }
}

/// The most bytes of the project's folder name in an export's file name.
const PROJECT_CAP: usize = 150;

/// `<date> <project> <harness> <id8>.md`, the plan's file name (the date is the session's last
/// update, local time).
pub fn file_name(s: &SessionSummary) -> String {
    let project = s
        .project
        .as_deref()
        .and_then(|p| p.file_name())
        .map_or_else(|| "no-project".into(), |n| n.to_string_lossy().into_owned());
    // A folder name can be as long as a whole file name may be: leave room for the rest.
    let project = &project[..project.floor_char_boundary(PROJECT_CAP)];
    let name = format!(
        "{} {} {} {}.md",
        local(s.updated).format("%Y-%m-%d"),
        project,
        s.key.harness.code(),
        short(&s.key.id)
    );
    // No path separators or characters Windows refuses in a file name.
    name.chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '-',
            c => c,
        })
        .collect()
}

/// What a message's heading calls its author.
pub fn author(role: Role, harness: HarnessId) -> &'static str {
    match role {
        Role::User => "you",
        Role::Agent => agent_name(harness),
        Role::Tool => "tool",
        Role::Shell => "shell",
        Role::Diff => "diff",
        Role::Code => "code",
    }
}

/// What each harness's agent calls itself in a transcript (the prototype's `H[h].ag`).
pub fn agent_name(h: HarnessId) -> &'static str {
    match h {
        HarnessId::Cla => "claude",
        HarnessId::Cdx => "codex",
        HarnessId::Agy => "agy",
        HarnessId::Cpc | HarnessId::Cpv => "copilot",
        HarnessId::Grk => "grok",
        HarnessId::Vib => "vibe",
        HarnessId::Cur => "agent",
        HarnessId::Dvn => "devin",
        HarnessId::Kir => "kiro-cli",
        HarnessId::Zed => "zed",
        HarnessId::Opc => "opencode",
        HarnessId::Aid => "aider",
        HarnessId::Cln => "cline",
        HarnessId::Fdr => "droid",
        HarnessId::Qwn => "qwen",
        HarnessId::Kil => "kilo",
        HarnessId::Gse => "goose",
        HarnessId::Cnt => "cn",
    }
}

/// The session as Markdown. `hits` are `(msg idx, ranges)` into the messages' text.
pub fn markdown(
    s: &SessionSummary,
    messages: &[Message],
    hits: &[(u32, Vec<Range<usize>>)],
    opts: &ExportOptions,
) -> String {
    render(s, messages, hits, opts, None)
}

/// What follows a message the index holds only in part.
const CUT: &str = "*… truncated · the index holds only the start of this message*";

/// The session as redacted Markdown with all the index holds of its messages, for when no other
/// copy will be left: tool messages whole, and a note after each message the index cut.
pub(crate) fn everything(s: &SessionSummary, t: &Transcript) -> String {
    let opts = ExportOptions {
        tools: true,
        shell_output: true,
        redact: true,
        bold_hits: false,
        front_matter: true,
    };
    render(s, &t.messages, &[], &opts, Some(&t.truncated))
}

/// `whole`: keep tool messages whole and say which messages, by idx, the index cut.
fn render(
    s: &SessionSummary,
    messages: &[Message],
    hits: &[(u32, Vec<Range<usize>>)],
    opts: &ExportOptions,
    whole: Option<&BTreeSet<u32>>,
) -> String {
    let clean = |t: &str| -> String {
        if opts.redact {
            redact(t).into_owned()
        } else {
            t.to_string()
        }
    };
    let mut out = String::new();
    if opts.front_matter {
        out.push_str("---\n");
        let mut field = |k: &str, v: &str| out.push_str(&format!("{k}: {}\n", yaml(v)));
        field("harness", s.key.harness.code());
        field("session", &s.key.id);
        if let Some(p) = &s.project {
            field("project", &clean(&p.to_string_lossy()));
        }
        if let Some(m) = s.models.first() {
            field("model", m);
        }
        if let Some(b) = &s.branch {
            field("branch", &clean(b));
        }
        field("started", &s.started.to_rfc3339());
        field("updated", &s.updated.to_rfc3339());
        out.push_str("---\n\n");
    }
    let project = s
        .project
        .as_ref()
        .map_or_else(|| "(no project)".into(), |p| clean(&p.to_string_lossy()));
    out.push_str(&format!(
        "# {} · {} · {}\n",
        project,
        s.key.harness.code(),
        local(s.started).format("%Y-%m-%d %H:%M")
    ));
    for m in messages {
        if m.role == Role::Tool && !opts.tools {
            continue;
        }
        let when =
            m.ts.map(|t| format!(" · {}", local(t).format("%H:%M")))
                .unwrap_or_default();
        out.push_str(&format!("\n## {}{when}\n\n", author(m.role, s.key.harness)));
        let ranges: &[Range<usize>] = if opts.bold_hits {
            hits.iter()
                .find(|(idx, _)| *idx == m.idx)
                .map_or(&[], |(_, r)| r.as_slice())
        } else {
            &[]
        };
        match m.role {
            Role::User | Role::Agent => {
                // Redact first, so no `**` ever splits a secret out of its rule's reach.
                let text = clean(&m.text);
                let ranges = if text == m.text {
                    ranges.to_vec()
                } else {
                    remap_ranges(&m.text, ranges, &text)
                };
                out.push_str(&bold(&text, &ranges));
                out.push('\n');
                if let Some(fence) = whole.and_then(|_| open_fence(&text)) {
                    if text.ends_with('\n') {
                        out.pop();
                    }
                    out.push_str(&format!("{fence}\n"));
                }
            }
            Role::Tool if whole.is_some() => {
                for f in &m.files {
                    let path = f.to_string_lossy();
                    if !m.text.contains(&*path) {
                        out.push_str(&code_line(&clean(&path)));
                        out.push('\n');
                    }
                }
                out.push_str(&code_line(&clean(&m.text)));
            }
            Role::Tool => {
                let line = m.text.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
                out.push_str(&format!("`{}`\n", clean(line.trim()).replace('`', "'")));
            }
            Role::Shell => {
                let text = clean(&m.text);
                let mut lines = text.lines();
                let cmd = lines.next().unwrap_or("");
                let mut body = format!("$ {cmd}");
                if opts.shell_output {
                    for l in lines {
                        body.push('\n');
                        body.push_str(l);
                    }
                }
                out.push_str(&fenced("sh", &body));
            }
            Role::Diff => out.push_str(&fenced("diff", &clean(&m.text))),
            Role::Code => {
                if let Some(f) = m.files.first() {
                    out.push_str(&format!("`{}`\n\n", clean(&f.to_string_lossy())));
                }
                // The rest of the line that opened the block: it can be more than a language.
                let lang = clean(m.lang.as_deref().unwrap_or(""));
                out.push_str(&fenced(&lang, &clean(&m.text)));
            }
        }
        if whole.is_some_and(|cut| cut.contains(&m.idx)) {
            out.push_str(&format!("\n{CUT}\n"));
        }
    }
    out
}

/// Byte ranges of `old` re-found in `new`, which holds the same text with some spans changed
/// (redacted vs revealed): each range's text is looked up in order after the previous one.
/// Ranges whose text holds a redaction mark, or that aren't found, are dropped.
pub fn remap_ranges(old: &str, ranges: &[Range<usize>], new: &str) -> Vec<Range<usize>> {
    let mut out = vec![];
    let mut from = 0;
    for r in ranges {
        let Some(needle) = old.get(r.clone()) else {
            continue;
        };
        if needle.is_empty() || needle.contains('█') {
            continue;
        }
        if let Some(at) = new.get(from..).and_then(|rest| rest.find(needle)) {
            let start = from + at;
            out.push(start..start + needle.len());
            from = start + needle.len();
        }
    }
    out
}

/// `text` with `ranges` wrapped in `**`.
fn bold(text: &str, ranges: &[Range<usize>]) -> String {
    // Hits apart only by spaces read as one: `**rate limit**`.
    let mut merged: Vec<Range<usize>> = vec![];
    for r in ranges {
        match merged.last_mut() {
            Some(last)
                if last.end <= r.start
                    && text
                        .get(last.end..r.start)
                        .is_some_and(|gap| gap.trim().is_empty() && !gap.contains('\n')) =>
            {
                last.end = r.end
            }
            _ => merged.push(r.clone()),
        }
    }
    let ranges = &merged;
    let mut out = String::with_capacity(text.len() + ranges.len() * 4);
    let mut at = 0;
    for r in ranges {
        if r.start < at || r.end > text.len() || r.start >= r.end {
            continue;
        }
        let (Some(before), Some(hit)) = (text.get(at..r.start), text.get(r.clone())) else {
            continue;
        };
        out.push_str(before);
        out.push_str("**");
        out.push_str(hit);
        out.push_str("**");
        at = r.end;
    }
    out.push_str(&text[at..]);
    out
}

/// A fenced block whose fence is longer than any backtick run inside it.
fn fenced(lang: &str, body: &str) -> String {
    let longest = body.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat(longest.max(2) + 1);
    let body = body.trim_end_matches('\n');
    format!("{fence}{lang}\n{body}\n{fence}\n")
}

/// `text` unchanged as code: inline when it is one line, in a fenced block when that can't hold it.
fn code_line(text: &str) -> String {
    let line = text.trim_end_matches('\n');
    if line.trim() == line && !line.is_empty() && !line.contains(['\n', '\r', '`']) {
        format!("`{line}`\n")
    } else {
        fenced("", text)
    }
}

/// The line that closes the fenced block `text` leaves open, indented as the one that opened it.
/// Without it, that block would run on over the messages after it. A block in a list needs none:
/// the next message's heading ends the list, and the block with it.
fn open_fence(text: &str) -> Option<String> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut open: Option<(usize, char, usize)> = None;
    // How far a line is indented to be in the current list item.
    let mut item: Option<usize> = None;
    let mut after_text = false;
    for line in text.lines() {
        let rest = line.trim_start_matches(' ');
        let indent = line.len() - rest.len();
        let fence = fence(rest).filter(|_| indent <= 3);
        if let Some((_, opened, least)) = open {
            if fence.is_some_and(|(mark, len, after)| {
                mark == opened && len >= least && after.trim().is_empty()
            }) {
                open = None;
            }
            continue;
        }
        if rest.trim().is_empty() {
            after_text = false;
            continue;
        }
        if item.is_some_and(|content| indent >= content) {
            after_text = fence.is_none();
            continue;
        }
        if let Some(content) = list_item(rest, after_text && item.is_none()).filter(|_| indent <= 3)
        {
            item = Some(indent + content);
            after_text = true;
        } else if let Some((mark, len, _)) = fence {
            item = None;
            open = Some((indent, mark, len));
        } else {
            // Text right under an item's text goes on with it.
            if !after_text || rest.starts_with(['#', '>']) {
                item = None;
            }
            after_text = !rest.starts_with(['#', '>']);
        }
    }
    open.map(|(indent, mark, len)| " ".repeat(indent) + &mark.to_string().repeat(len))
}

/// The mark, length and rest of a line that opens or closes a fenced block.
fn fence(line: &str) -> Option<(char, usize, &str)> {
    let mark = line.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let after = line.trim_start_matches(mark);
    let len = line.len() - after.len();
    // Backticks further on make it inline code.
    (len >= 3 && !(mark == '`' && after.contains('`'))).then_some((mark, len, after))
}

/// How far into `line` the content of the list item it starts begins, if it starts one. Right
/// under a paragraph (`in_text`), only a bullet or a `1` with something after it does.
fn list_item(line: &str, in_text: bool) -> Option<usize> {
    let digits = line.len() - line.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let marker = match line[digits..].chars().next()? {
        '-' | '+' | '*' if digits == 0 => 1,
        '.' | ')' if (1..=9).contains(&digits) => digits + 1,
        _ => return None,
    };
    let after = &line[marker..];
    let content = after.trim_start_matches([' ', '\t']);
    let spaces = after.len() - content.len();
    let rule = |mark: char| line.chars().all(|c| c == mark || c == ' ' || c == '\t');
    let is_rule = matches!(line.chars().next(), Some(c @ ('-' | '*')) if rule(c) && line.matches(c).count() >= 3);
    if is_rule || (spaces == 0 && !content.is_empty()) {
        return None;
    }
    if in_text && (content.is_empty() || (digits > 0 && line[..digits].parse() != Ok(1))) {
        return None;
    }
    // Five spaces or more start indented code, one space in.
    Some(if content.is_empty() || spaces > 4 {
        marker + 1
    } else {
        marker + spaces
    })
}

/// A YAML scalar: JSON strings are valid YAML.
fn yaml(v: &str) -> String {
    serde_json::to_string(v).expect("strings serialise")
}

fn local(t: DateTime<Utc>) -> DateTime<Local> {
    t.with_timezone(&Local)
}

fn short(id: &str) -> &str {
    match id.char_indices().nth(8) {
        Some((i, _)) => &id[..i],
        None => id,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bold_wraps_each_range() {
        assert_eq!(bold("a rate limit b", &[2..6, 7..12]), "a **rate limit** b");
        assert_eq!(bold("rate, limit", &[0..4, 6..11]), "**rate**, **limit**");
        assert_eq!(bold("abc", &[]), "abc");
    }

    #[test]
    fn fences_outgrow_backticks_inside() {
        assert_eq!(fenced("rs", "let x = 1;\n"), "```rs\nlet x = 1;\n```\n");
        assert_eq!(fenced("md", "```\nx\n```"), "````md\n```\nx\n```\n````\n");
    }

    #[test]
    fn ranges_are_found_again_in_the_revealed_text() {
        let old = "token ghp_…████████ and rate limit";
        let new = "token ghp_abcdefabcdef and rate limit";
        let at = old.find("rate").unwrap();
        let ranges = remap_ranges(old, &[6..old.find(" and").unwrap(), at..at + 10], new);
        let at = new.find("rate").unwrap();
        assert_eq!(ranges, vec![at..at + 10]);
    }
}
