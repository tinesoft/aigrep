//! The transcript reader (`drawReader` + `drawTranscript` + `layout`): a header with the
//! session's context, the messages laid out by role in a body at most 112 columns wide, and a
//! clickable hit map on the right edge.

use std::ops::Range;

use aigrep_core::{HarnessId, Message, Role};
use chrono::{DateTime, Local, Utc};
use ratatui::crossterm::event::KeyCode;
use ratatui::style::Color;

use super::canvas::{clip, width, Canvas, Rect32};
use super::chrome::{resume_command, resume_off};
use crate::app::{App, Click, Reader};
use crate::ui::text::REMOVED_MARK;

/// The widest the message body gets.
pub const BODY_MAX: i32 = 112;
/// Columns kept for the hit map on the right edge.
const MAP_W: i32 = 12;
pub const TRUNCATED: &str = "… truncated · R reveals full";
/// [`TRUNCATED`] in a removed session, whose full text is nowhere to reveal from.
const TRUNCATED_REMOVED: &str = "… truncated";

fn local(t: DateTime<Utc>) -> DateTime<Local> {
    t.with_timezone(&Local)
}

fn hhmm(t: Option<DateTime<Utc>>) -> String {
    t.map_or_else(|| "—".into(), |t| local(t).format("%H:%M").to_string())
}

pub(crate) fn short(id: &str) -> String {
    id.chars().take(8).collect()
}

/// What each harness's agent calls itself in a transcript (the prototype's `H[h].ag`).
fn agent_name(h: HarnessId) -> &'static str {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Plain,
    Match,
    /// A redaction mark.
    Secret,
    /// A secret shown in clear text (the prototype's `S` cells).
    Revealed,
}

type Cell = (char, Kind);

/// A message's text as cells split into lines, with matches, redaction marks and revealed
/// `secrets` tagged.
fn cell_lines(text: &str, ranges: &[Range<usize>], secrets: &[Range<usize>]) -> Vec<Vec<Cell>> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut lines = vec![vec![]];
    for (i, &(b, ch)) in chars.iter().enumerate() {
        if ch == '\n' {
            lines.push(vec![]);
            continue;
        }
        let kind = if secrets.iter().any(|r| r.contains(&b)) {
            Kind::Revealed
        } else if ranges.iter().any(|r| r.contains(&b)) {
            Kind::Match
        } else if ch == '█' || (ch == '…' && chars.get(i + 1).is_some_and(|(_, n)| *n == '█'))
        {
            Kind::Secret
        } else {
            Kind::Plain
        };
        let ch = match ch {
            '\t' => ' ',
            '\r' => continue,
            c => c,
        };
        lines.last_mut().expect("one line").push((ch, kind));
    }
    lines
}

fn plain(s: &str) -> Vec<Cell> {
    s.chars().map(|c| (c, Kind::Plain)).collect()
}

/// Word-wraps one line of cells at `w` (the prototype's `wrapCells`).
fn wrap(cells: &[Cell], w: usize) -> Vec<Vec<Cell>> {
    let w = w.max(1);
    let mut lines = vec![];
    let mut cur: Vec<Cell> = vec![];
    let words = cells.split(|c| c.0 == ' ');
    let mut first = true;
    for word in words {
        if !first && !cur.is_empty() {
            cur.push((' ', Kind::Plain));
        }
        first = false;
        if word.is_empty() {
            continue;
        }
        let mut word = word;
        if cur.len() + word.len() > w && !cur.is_empty() {
            while cur.last().is_some_and(|c| c.0 == ' ') {
                cur.pop();
            }
            lines.push(std::mem::take(&mut cur));
        }
        while word.len() > w {
            lines.push(word[..w].to_vec());
            word = &word[w..];
        }
        cur.extend_from_slice(word);
    }
    while cur.last().is_some_and(|c| c.0 == ' ') {
        cur.pop();
    }
    if !cur.is_empty() || lines.is_empty() {
        lines.push(cur);
    }
    lines
}

/// How a line is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Style {
    /// A message head (`you`, agent name, `$ cmd`, file): time and `◆ hit` follow it.
    Head,
    /// A collapsed tool call: faint, time on the right.
    Tool,
    /// Prose.
    Body,
    /// Shell output, diff and code lines, on `panelAlt`.
    Block,
    /// The truncation note.
    Note,
}

struct Line {
    /// Index into the transcript's messages; `None` for the blank line between messages.
    mi: Option<usize>,
    style: Style,
    role: Role,
    cells: Vec<Cell>,
    fg: Color,
    bold: bool,
}

/// Lays the messages out at width `w` (the prototype's `layout`).
fn layout(c: &Canvas, r: &Reader, w: usize) -> Vec<Line> {
    let p = c.p;
    let mut out = vec![];
    let name = agent_name(r.session.key.harness);
    for (mi, m) in r.transcript.messages.iter().enumerate() {
        let ranges = r
            .hits
            .iter()
            .find(|h| h.0 == m.idx)
            .map_or(&[][..], |h| &h.1[..]);
        let secrets = r.secrets.get(&m.idx).map_or(&[][..], |s| &s[..]);
        let mut lines = cell_lines(&m.text, ranges, secrets);
        let line = |style, cells, fg, bold| Line {
            mi: Some(mi),
            style,
            role: m.role,
            cells,
            fg,
            bold,
        };
        match m.role {
            Role::Tool => {
                let mut cells = lines.swap_remove(0);
                cells.extend(plain("  ▸ collapsed"));
                out.push(line(Style::Tool, cells, p.faint, false));
            }
            Role::User | Role::Agent => {
                let label = if m.role == Role::User { "you" } else { name };
                out.push(line(Style::Head, plain(label), p.fg, true));
                for l in &lines {
                    for wl in wrap(l, w) {
                        out.push(line(Style::Body, wl, p.fg, false));
                    }
                }
            }
            Role::Shell => {
                let mut head = plain("$ ");
                head.extend(lines.remove(0));
                out.push(line(Style::Head, head, p.fg, true));
                for l in lines {
                    out.push(line(Style::Block, l, p.dim, false));
                }
            }
            Role::Diff => {
                let head = lines.remove(0);
                out.push(line(Style::Head, head, p.fg, true));
                for l in lines {
                    let fg = match l.first().map(|c| c.0) {
                        Some('+') => p.good,
                        Some('-') => p.bad,
                        _ => p.dim,
                    };
                    out.push(line(Style::Block, l, fg, false));
                }
            }
            Role::Code => {
                let file = m
                    .files
                    .first()
                    .map_or_else(|| "code".to_string(), |f| f.display().to_string());
                let lang = m.lang.as_deref().unwrap_or("text");
                out.push(line(
                    Style::Head,
                    plain(&format!("{file} · {lang}")),
                    p.fg,
                    true,
                ));
                for l in lines {
                    out.push(line(Style::Block, l, p.fg, false));
                }
            }
        }
        if r.transcript.is_truncated(m.idx) {
            let note = if r.session.removed {
                TRUNCATED_REMOVED
            } else {
                TRUNCATED
            };
            out.push(line(Style::Note, plain(note), p.warn, false));
        }
        out.push(Line {
            mi: None,
            style: Style::Body,
            role: m.role,
            cells: vec![],
            fg: p.fg,
            bold: false,
        });
    }
    out
}

/// Draws cells clipped to `w` (an ending `…` when cut); returns the cells drawn.
#[allow(clippy::too_many_arguments)]
fn cells(
    c: &mut Canvas,
    x: i32,
    y: i32,
    cells: &[Cell],
    w: i32,
    fg: Color,
    bg: Option<Color>,
    bold: bool,
) -> i32 {
    if w <= 0 {
        return 0;
    }
    let p = c.p;
    let cut = cells.len() as i32 > w;
    let n = (cells.len() as i32).min(w);
    for (i, &(ch, kind)) in cells.iter().take(n as usize).enumerate() {
        let ch = if cut && i as i32 == n - 1 { '…' } else { ch };
        let (col, b) = match kind {
            Kind::Match => (p.accent, true),
            Kind::Secret => (p.warn, false),
            Kind::Revealed => (p.bad, true),
            Kind::Plain => (fg, bold),
        };
        c.put(x + i as i32, y, ch, col, bg, b);
    }
    n
}

pub(crate) fn glyph(c: &mut Canvas, x: i32, y: i32, role: Role, bg: Option<Color>) {
    let col = c.p.role(role);
    c.text(x, y, role.glyph(), col, bg, role == Role::User);
}

/// The reader fills the screen between the header and the hints (the query box goes).
pub fn area(cols: i32, rows: i32) -> Rect32 {
    Rect32::new(3, 2, cols - 6, rows - 6)
}

pub fn draw(c: &mut Canvas, app: &mut App, r: Rect32) {
    let p = c.p;
    let Some(rd) = app.reader.take() else { return };
    let mut rd = rd;
    c.boxed(r, Some("Transcript"), p.accent, p.accent, true);
    header(c, app, &rd, r);
    c.hline(r.x + 1, r.y + 3, r.w - 2, p.border);

    let body = Rect32::new(r.x + 2, r.y + 4, (r.w - 5 - MAP_W).min(BODY_MAX), r.h - 5);
    transcript(c, &mut rd, body, false);

    // hit map
    let mx = r.x + r.w - MAP_W;
    c.text(mx, r.y + 4, "hits", p.dim, None, false);
    for (i, (idx, _)) in rd.hits.iter().enumerate() {
        let yy = r.y + 5 + i as i32;
        if yy > r.y + r.h - 2 {
            break;
        }
        let on = i == rd.hit;
        let ts = rd
            .transcript
            .messages
            .iter()
            .find(|m| m.idx == *idx)
            .and_then(|m| m.ts);
        let (mark, mc, tc) = if on {
            ('◆', p.accent, p.fg)
        } else {
            ('◇', p.faint, p.dim)
        };
        c.put(mx, yy, mark, mc, None, on);
        c.text(mx + 2, yy, &hhmm(ts), tc, None, false);
        app.hits.reg(mx, yy, 7, 1, Click::ReaderHit(i));
    }
    app.reader = Some(rd);
}

fn header(c: &mut Canvas, app: &mut App, rd: &Reader, r: Rect32) {
    let p = c.p;
    let s = &rd.session;
    let y = r.y + 1;
    let right = r.x + r.w - 3;
    let hl = format!(
        "hit {}/{}",
        if rd.hits.is_empty() { 0 } else { rd.hit + 1 },
        rd.hits.len()
    );
    let hx = c.rtext(right, y, &hl, p.accent, None, true);
    // The mark keeps its place when the fields before it are cut.
    let mark_w = if s.removed {
        width(REMOVED_MARK) + 2
    } else {
        0
    };

    let mut x = r.x + 3;
    x += c.chip(x, y, s.key.harness) + 1;
    let name = s.harness_name();
    x += c.text(x, y, name, p.fg, None, true) + 2;
    let orphan = s
        .project
        .as_deref()
        .is_some_and(|pr| !app.project_exists(pr));
    let proj = s
        .project
        .as_deref()
        .map_or_else(|| "(no project)".to_string(), |pr| app.display_path(pr));
    let fields = [
        (proj, if orphan { p.bad } else { p.info }, true),
        (
            s.branch
                .as_ref()
                .map_or_else(String::new, |b| format!("⎇ {b}")),
            p.dim,
            false,
        ),
        (
            s.models
                .first()
                .cloned()
                .unwrap_or_else(|| "model unknown".into()),
            p.dim,
            false,
        ),
        (
            local(s.started).format("%Y-%m-%d %H:%M").to_string(),
            p.dim,
            false,
        ),
        (
            format!("· {} min", (s.updated - s.started).num_minutes().max(0)),
            p.dim,
            false,
        ),
    ];
    for (text, col, bold) in fields {
        if text.is_empty() {
            continue;
        }
        let room = hx - 2 - mark_w - x;
        if room < 4 {
            break;
        }
        x += c.text(x, y, &clip(&text, room), col, None, bold) + 2;
    }
    if s.removed {
        c.text(x.min(hx - mark_w), y, REMOVED_MARK, p.warn, None, true);
    }

    // n next  N prev
    let y2 = y + 1;
    let nx = c.rtext(right, y2, "prev", p.dim, None, false);
    c.rtext(nx - 2, y2, "N", p.accent, None, true);
    let nx2 = c.rtext(nx - 6, y2, "next", p.dim, None, false);
    c.rtext(nx2 - 2, y2, "n", p.accent, None, true);
    app.hits
        .reg(nx2 - 2, y2, 6, 1, Click::Press(KeyCode::Char('n')));
    app.hits
        .reg(nx - 2, y2, 6, 1, Click::Press(KeyCode::Char('N')));

    let mut line = format!(
        "{}…  ·  {} messages  ·  ",
        short(&s.key.id),
        rd.transcript.messages.len()
    );
    if let Some(parent) = &s.parent {
        line += &format!("↳ subagent of {}…  ·  ", short(&parent.id));
    }
    line += &match resume_command(s, app) {
        Some(cmd) => format!("resume: {cmd}"),
        None => format!(
            "{}: n/a — {}",
            if s.removed {
                "resume and reveal"
            } else {
                "resume"
            },
            resume_off(s).unwrap_or_default()
        ),
    };
    c.text(
        r.x + 3,
        y2,
        &clip(&line, nx2 - 4 - r.x - 3),
        p.faint,
        None,
        false,
    );
}

/// The message body (`drawTranscript`). `compact` (the Split pane) indents the text by 4
/// instead of 6.
pub(crate) fn transcript(c: &mut Canvas, rd: &mut Reader, b: Rect32, compact: bool) {
    let p = c.p;
    let gx = b.x + 1;
    let indent = if compact { 4 } else { 6 };
    let tx = b.x + indent;
    let tw = b.w - indent - 2;
    let lines = layout(c, rd, tw.max(1) as usize);
    let cur = rd
        .current()
        .and_then(|idx| rd.transcript.messages.iter().position(|m| m.idx == idx));
    let hit_msgs: Vec<u32> = rd.hits.iter().map(|h| h.0).collect();
    let h = b.h.max(0) as usize;
    let first = lines
        .iter()
        .position(|l| l.mi.is_some() && l.mi == cur)
        .unwrap_or(0);
    let max = lines.len().saturating_sub(h);
    let sc = rd.scroll.unwrap_or(first.saturating_sub(h / 3)).min(max);
    rd.top = sc;
    rd.lines = lines.len();
    rd.height = h;

    for k in 0..h {
        let Some(l) = lines.get(k + sc) else { break };
        let Some(mi) = l.mi else { continue };
        let y = b.y + k as i32;
        let is_cur = Some(mi) == cur;
        let head = matches!(l.style, Style::Head | Style::Tool);
        let block = l.style == Style::Block;
        let bg = if block {
            Some(p.panel_alt)
        } else if is_cur && head {
            Some(p.sel)
        } else {
            None
        };
        if block {
            c.fill(tx - 1, y, tw + 2, 1, p.panel_alt);
        }
        if is_cur && head {
            c.fill(b.x, y, b.w, 1, p.sel);
            c.put(b.x, y, '▌', p.accent, Some(p.sel), false);
        } else if is_cur {
            c.put(b.x, y, '▏', p.accent, None, false);
        }
        let m: &Message = &rd.transcript.messages[mi];
        match l.style {
            Style::Head => {
                glyph(c, gx, y, l.role, bg);
                let n = cells(c, tx, y, &l.cells, tw - 14, l.fg, bg, l.bold);
                c.text(tx + n + 2, y, &hhmm(m.ts), p.faint, bg, false);
                if hit_msgs.contains(&m.idx) {
                    c.text(tx + n + 8, y, "◆ hit", p.accent, bg, true);
                }
            }
            Style::Tool => {
                glyph(c, gx, y, l.role, bg);
                cells(c, tx, y, &l.cells, tw - 7, l.fg, bg, false);
                c.rtext(tx + tw - 1, y, &hhmm(m.ts), p.faint, bg, false);
            }
            Style::Note | Style::Body | Style::Block => {
                cells(c, tx, y, &l.cells, tw, l.fg, bg, l.bold);
            }
        }
    }

    if lines.len() > h && h > 0 {
        let th = ((h * h) as f32 / lines.len() as f32).round().max(1.0) as usize;
        let ty = ((h - th) as f32 * sc as f32 / max.max(1) as f32).round() as usize;
        for j in 0..h {
            let col = if j >= ty && j < ty + th {
                p.accent
            } else {
                p.border
            };
            c.put(b.x + b.w, b.y + j as i32, '│', col, None, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(lines: &[Vec<Cell>]) -> Vec<String> {
        lines
            .iter()
            .map(|l| l.iter().map(|c| c.0).collect())
            .collect()
    }

    #[test]
    fn wrap_breaks_at_words_and_splits_long_ones() {
        let cells = plain("the quick brown fox jumps");
        assert_eq!(text(&wrap(&cells, 10)), ["the quick", "brown fox", "jumps"]);
        assert_eq!(text(&wrap(&plain("abcdefghij"), 4)), ["abcd", "efgh", "ij"]);
        assert_eq!(text(&wrap(&[], 4)), [""]);
    }

    #[test]
    fn cell_lines_tag_matches_and_secrets() {
        let lines = cell_lines("a rate\nkey …██", std::slice::from_ref(&(2..6)), &[]);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0][2].1, Kind::Match);
        assert_eq!(lines[0][0].1, Kind::Plain);
        assert_eq!(lines[1][4].1, Kind::Secret);
        let lines = cell_lines("key sk-123 ok", &[], std::slice::from_ref(&(4..10)));
        assert_eq!(lines[0][4].1, Kind::Revealed);
        assert_eq!(lines[0][11].1, Kind::Plain);
    }
}
