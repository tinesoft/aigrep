//! Layout 3, Tree (`drawTree`): the 76-wide harness › project › session › hit tree, and on its
//! right the `Project` panel (folder status, branch, last session, actions) over the
//! `Saved & recent searches` box. Narrow terminals drop the right column.

use aigrep_core::format::ago;
use aigrep_core::{adapters, MatchMode, SessionSummary};
use chrono::{DateTime, Local, Utc};

use super::canvas::{clip, width, Canvas, Rect32};
use super::chrome::{resume_command, resume_off};
use super::reader::{glyph, short};
use super::results::{hhmm, shell_prefix};
use super::text;
use crate::app::{App, Click, Outcome, TreeRow};
use crate::ui::text::{ago_short, plural, REMOVED_MARK};
use ratatui::crossterm::event::KeyCode;

/// The tree's width (the prototype's `tw`).
const TW: i32 = 76;
/// The project panel's height.
const PH: i32 = 14;
/// Below this the right column is dropped.
const MIN_PW: i32 = 34;

fn local(t: DateTime<Utc>) -> DateTime<Local> {
    t.with_timezone(&Local)
}

pub fn draw(c: &mut Canvas, app: &mut App, r: Rect32) {
    let room = r.w - TW - 2;
    let tw = if room >= MIN_PW { TW } else { r.w };
    tree(c, app, Rect32::new(r.x, r.y, tw, r.h));
    if room >= MIN_PW {
        let px = r.x + TW + 2;
        let ph = PH.min(r.h / 2).max(8);
        project(c, app, Rect32::new(px, r.y, room, ph));
        searches(c, app, Rect32::new(px, r.y + ph, room, r.h - ph));
    }
}

fn tree(c: &mut Canvas, app: &mut App, r: Rect32) {
    let p = c.p;
    c.boxed(
        r,
        Some("Tree · harness › project › session › hit"),
        p.accent,
        p.accent,
        true,
    );
    let rows = app.tree_rows();
    if rows.is_empty() {
        let (msg, col) = match app.outcome() {
            Outcome::Error(e) => (e.clone(), p.bad),
            _ => ("no hits".to_string(), p.dim),
        };
        c.text(r.x + 3, r.y + 2, &clip(&msg, r.w - 5), col, None, false);
        return;
    }
    let vis = (r.h - 3).max(1) as usize;
    let sel = app.tree().selected(&rows).unwrap_or(0);
    let tr = &mut app.tree;
    if sel < tr.scroll {
        tr.scroll = sel;
    }
    if sel >= tr.scroll + vis {
        tr.scroll = sel + 1 - vis;
    }
    let scroll = tr.scroll;
    let groups = app.outcome().groups().to_vec();
    let re = r.x + r.w - 3;
    for k in 0..vis {
        let i = k + scroll;
        let Some(row) = rows.get(i) else { break };
        let y = r.y + 2 + k as i32;
        let on = i == sel;
        let bg = on.then_some(p.sel);
        let fg = if on { p.sel_fg } else { p.fg };
        if on {
            c.fill(r.x + 1, y, r.w - 2, 1, p.sel);
            c.put(r.x + 1, y, '▌', p.accent, bg, false);
        }
        let arrow = |open: bool| if open { '▾' } else { '▸' };
        match row {
            TreeRow::Harness {
                h,
                open,
                sessions,
                hits,
            } => {
                c.put(r.x + 3, y, arrow(*open), p.faint, bg, false);
                c.chip(r.x + 5, y, *h);
                let nm = h.name();
                c.text(r.x + 11, y, nm, fg, bg, true);
                if let Some(info) = adapters::registry()
                    .iter()
                    .map(|a| a.info())
                    .find(|i| i.id == *h)
                {
                    let (dot, dcol) = p.support_dot(info.support);
                    c.text(r.x + 12 + width(nm), y, dot, dcol, bg, false);
                }
                let right = format!(
                    "{} · {}",
                    plural(*hits, "hit"),
                    plural(sessions.len(), "session")
                );
                c.rtext(re, y, &right, p.dim, bg, false);
            }
            TreeRow::Project {
                path,
                open,
                sessions,
                ..
            } => {
                c.put(r.x + 6, y, arrow(*open), p.faint, bg, false);
                let orphan = path
                    .as_deref()
                    .is_some_and(|pp| pp.is_absolute() && !app.project_exists(pp));
                let label = path
                    .as_deref()
                    .map_or_else(|| "(no project)".to_string(), |pp| app.display_path(pp));
                let right = plural(sessions.len(), "session");
                let rx = re - width(&right) - 2;
                let tail = if orphan { 12 } else { 0 };
                let label = clip(&label, rx - (r.x + 8) - tail);
                let col = match (orphan, path.is_some()) {
                    (true, _) => p.bad,
                    (false, true) => p.info,
                    (false, false) => p.faint,
                };
                let lw = c.text(r.x + 8, y, &label, col, bg, on);
                if orphan {
                    c.text(r.x + 9 + lw, y, "✗ orphaned", p.bad, bg, false);
                }
                c.rtext(re, y, &right, p.dim, bg, false);
            }
            TreeRow::Session { g, s, open } => {
                let sr = &groups[*g].sessions[*s];
                let ss = &sr.session;
                c.put(r.x + 9, y, arrow(*open), p.faint, bg, false);
                let when = local(ss.started).format("%Y-%m-%d %H:%M").to_string();
                c.text(r.x + 11, y, &when, p.dim, bg, false);
                c.text(r.x + 29, y, &short(&ss.key.id), p.faint, bg, false);
                let right = plural(sr.hit_count, "hit");
                let mut rx = c.rtext(re, y, &right, p.dim, bg, false) - 3;
                if ss.removed {
                    rx = c.rtext(rx, y, REMOVED_MARK, p.warn, bg, false) - 3;
                }
                if let Some(br) = &ss.branch {
                    let w = (rx - (r.x + 39) - 2).min(if ss.removed { 13 } else { 20 });
                    if w >= 2 {
                        let b = format!("⎇ {}", clip(br, w));
                        c.text(r.x + 39, y, &b, p.dim, bg, false);
                    }
                }
            }
            TreeRow::Hit { g, s, h } => {
                let hit = &groups[*g].sessions[*s].hits[*h];
                c.text(r.x + 11, y, "├", p.border, bg, false);
                glyph(c, r.x + 13, y, hit.role, bg);
                let (line, ranges) = text::one_line(&hit.text, &hit.hit.ranges);
                let (line, ranges) = shell_prefix(hit.role, line, ranges);
                text::rich(c, r.x + 16, y, &line, &ranges, re - r.x - 16 - 6, fg, bg);
                c.rtext(re, y, &hhmm(hit.ts), p.faint, bg, false);
            }
        }
        app.hits.reg(r.x + 1, y, r.w - 2, 1, Click::TreeRow(i));
    }
}

fn project(c: &mut Canvas, app: &mut App, r: Rect32) {
    let p = c.p;
    c.boxed(r, Some("Project"), p.border, p.fg, false);
    let Some(pos) = app.current() else {
        return;
    };
    let s: SessionSummary = app.session_at(pos).session.clone();
    let (px, pw) = (r.x, r.w);
    let orphan = app.orphan_of(&s).is_some();
    let info = s.project.as_deref().and_then(|pp| app.project_info(pp));
    let head = s
        .project
        .as_deref()
        .map_or_else(|| "(no project)".to_string(), |pp| app.display_path(pp));
    let hcol = match (orphan, s.project.is_some()) {
        (true, _) => p.bad,
        (false, true) => p.info,
        (false, false) => p.faint,
    };
    c.text(px + 3, r.y + 2, &clip(&head, pw - 6), hcol, None, true);

    let (status, scol) = if orphan {
        ("✗ orphaned · folder deleted".to_string(), p.bad)
    } else if s.project.is_none() {
        ("— no project recorded".to_string(), p.faint)
    } else {
        ("● exists".to_string(), p.good)
    };
    let (branch, bcol) = match (&s.branch, orphan) {
        (_, true) => ("— (no repo)".to_string(), p.faint),
        (None, _) => ("—".to_string(), p.faint),
        (Some(br), false) => match s.project.as_deref().and_then(|pp| app.checked_out(pp)) {
            Some(cur) if cur == *br => (format!("⎇ {br} · checked out"), p.fg),
            Some(cur) => (format!("⎇ {br} · {cur} is checked out"), p.warn),
            None => (format!("⎇ {br}"), p.fg),
        },
    };
    let now = app.now();
    let (last_t, last_h) = info.as_ref().map_or((s.updated, s.key.harness), |i| {
        (i.last_seen, i.last_harness)
    });
    let last = format!(
        "{} · {}",
        local(last_t).format("%Y-%m-%d %H:%M"),
        ago(now, last_t)
    );
    let sessions = match &info {
        Some(i) => {
            let n = i.harnesses.len();
            let word = if n == 1 { "harness" } else { "harnesses" };
            format!("{} across {n} {word}", i.sessions)
        }
        None => "—".to_string(),
    };
    let kv = [
        ("status", status, scol),
        ("branch", branch, bcol),
        ("last", last, p.fg),
        ("sessions", sessions, p.fg),
    ];
    for (i, (k, v, col)) in kv.iter().enumerate() {
        let y = r.y + 4 + i as i32;
        c.text(px + 3, y, k, p.dim, None, false);
        // the `last` row leaves room for the chip
        let w = if i == 2 { pw - 22 } else { pw - 16 };
        c.text(px + 13, y, &clip(v, w), *col, None, false);
    }
    c.chip(px + pw - 8, r.y + 6, last_h);

    // actions
    let off = resume_off(&s);
    let no_project = s.project.is_none();
    let no_pane = app.pane().is_none();
    let acts = [
        ("enter", "cd", KeyCode::Enter, orphan || no_project),
        ("r", "resume", KeyCode::Char('r'), orphan || off.is_some()),
        ("e", "editor", KeyCode::Char('e'), orphan || no_project),
        (
            "w",
            "pane",
            KeyCode::Char('w'),
            orphan || no_project || no_pane,
        ),
    ];
    let ay = r.y + 10;
    let mut ax = px + 3;
    for (k, l, code, dis) in acts {
        let x0 = ax;
        let kc = if dis { p.faint } else { p.accent };
        ax += c.text(ax, ay, &format!("[{k}]"), kc, None, !dis) + 1;
        ax += c.text(ax, ay, l, if dis { p.faint } else { p.fg }, None, false);
        app.hits.reg(x0, ay, ax - x0, 1, Click::Press(code));
        ax += 2;
    }
    if r.h < 13 {
        return;
    }
    let ly = r.y + 11;
    if orphan {
        c.text(px + 3, ly, "[a]", p.accent, None, true);
        c.text(
            px + 7,
            ly,
            "clean up leftovers with aikill",
            p.fg,
            None,
            false,
        );
        app.hits
            .reg(px + 3, ly, 34, 1, Click::Press(KeyCode::Char('a')));
    } else if let Some(why) = off {
        c.text(
            px + 3,
            ly,
            &clip(&format!("resume: {why}"), pw - 6),
            p.faint,
            None,
            false,
        );
    } else if let Some(cmd) = resume_command(&s, app) {
        c.text(
            px + 3,
            ly,
            &clip(&format!("$ {cmd}"), pw - 6),
            p.faint,
            None,
            false,
        );
    }
    if !orphan && no_pane && r.h >= 14 {
        let why = format!("pane: {}", app.pane_why());
        c.text(px + 3, r.y + 12, &clip(&why, pw - 6), p.faint, None, false);
    }
}

fn searches(c: &mut Canvas, app: &mut App, r: Rect32) {
    let p = c.p;
    // With remember searches off, the box lists saved searches only.
    let with_recent = app.shows_recent();
    let title = if with_recent {
        "Saved & recent searches"
    } else {
        "Saved searches"
    };
    c.boxed(r, Some(title), p.border, p.fg, false);
    let (px, pw) = (r.x, r.w);
    let foot = r.y + r.h - 2;
    let now = app.now();
    let saved = app.config().saved.clone();
    let recent = app.recent().to_vec();
    let mut yy = r.y + 2;
    c.text(px + 3, yy, "▍ saved", p.accent, None, true);
    yy += 1;
    if saved.is_empty() {
        let none = "none yet · ctrl-s saves a search";
        c.text(px + 5, yy, &clip(none, pw - 8), p.faint, None, false);
        yy += 1;
    }
    // Saved searches leave room for the recent header and one recent search.
    let saved_end = if with_recent { foot - 4 } else { foot - 1 };
    for (i, s) in saved.iter().enumerate() {
        if yy >= saved_end {
            break;
        }
        let on = app.query() == s.query;
        c.text(px + 3, yy, "★", p.warn, None, false);
        let col = if on { p.accent } else { p.fg };
        c.text(px + 5, yy, &clip(&s.query, pw - 10), col, None, on);
        app.hits.reg(px + 3, yy, pw - 6, 1, Click::LoadSaved(i));
        yy += 1;
    }
    yy += 1;
    if with_recent && yy < foot - 1 {
        c.text(px + 3, yy, "▍ recent", p.accent, None, true);
        yy += 1;
    }
    if with_recent && recent.is_empty() && yy < foot - 1 {
        let none = "your searches show up here";
        c.text(px + 5, yy, &clip(none, pw - 8), p.faint, None, false);
    }
    for (i, s) in recent.iter().enumerate() {
        if yy >= foot - 1 {
            break;
        }
        c.text(px + 3, yy, "◷", p.dim, None, false);
        c.text(px + 5, yy, &clip(&s.query, pw - 20), p.fg, None, false);
        let mcol = if s.mode == MatchMode::Regex {
            p.info
        } else {
            p.faint
        };
        c.text(px + pw - 14, yy, s.mode.name(), mcol, None, false);
        let when =
            s.at.as_deref()
                .and_then(|t| DateTime::parse_from_rfc3339(t).ok())
                .map(|t| ago_short(now, t.with_timezone(&Utc)))
                .unwrap_or_default();
        c.rtext(px + pw - 3, yy, &when, p.faint, None, false);
        app.hits.reg(px + 3, yy, pw - 6, 1, Click::LoadRecent(i));
        yy += 1;
    }
    let x = px + 3;
    let x = x + c.text(x, foot, "click to load · ", p.faint, None, false);
    let x = x + c.text(x, foot, "ctrl-s", p.accent, None, true);
    c.text(x + 1, foot, "save current", p.faint, None, false);
}
