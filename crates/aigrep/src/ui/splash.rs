//! The indexing splash (`drawSplash`): lens art, wordmark, tagline, a 64-cell progress bar,
//! the counts line, a streaming log of the stores found, and `esc start searching now`.
//!
//! `IndexProgress` counts store files, so the counts line reads
//! `indexed N sessions · X of Y files · n of 19 harnesses` (the prototype's "X of Y sessions"
//! needs a session total nobody knows before the files are read).

use aigrep_core::{HarnessId, StoreProgress};
use ratatui::crossterm::event::KeyCode;

use super::canvas::{clip, width, Canvas};
use super::start::draw_art;
use crate::app::{App, Click};
use crate::theme::SPINNER;
use crate::ui::text::{plural, thousands};

/// Log lines shown at most.
const LOG: usize = 14;

/// The lens art, wordmark and tagline; returns the art's first row.
pub(super) fn head(c: &mut Canvas) -> i32 {
    let p = c.p;
    let (cx, rows) = (c.cols() / 2, c.rows());
    // 6 at 40 rows; shorter terminals pull everything up and show fewer log lines.
    let y = 6.min(rows - 22).max(0);
    draw_art(c, cx - 10, y);
    let wm = "a i g r e p";
    c.text(cx - width(wm) / 2, y + 7, wm, p.accent, None, true);
    let tg = "search everything you ever asked your AI agents";
    c.text(cx - width(tg) / 2, y + 9, tg, p.dim, None, false);
    y
}

pub fn draw(c: &mut Canvas, app: &mut App) {
    let p = c.p;
    let (cols, rows) = (c.cols(), c.rows());
    let cx = cols / 2;
    let y = head(c);
    if app.live().rebuilding {
        let rb = "index format changed · rebuilding";
        c.text(cx - width(rb) / 2, y + 10, rb, p.warn, None, false);
    }

    let live = app.live();
    let stores: &[StoreProgress] = live.progress.as_ref().map_or(&[], |pr| &pr.stores);
    let (done, total, sessions) = live
        .progress
        .as_ref()
        .map_or((0, 0, 0), |pr| (pr.done, pr.total, pr.sessions));
    let finished = !live.indexing && live.progress.is_some();
    let pct = if finished || (total > 0 && done >= total) {
        100
    } else {
        (done * 100).checked_div(total).unwrap_or(0)
    };

    let bw = 64;
    let f = (bw * pct as i32 + 50) / 100;
    let bar = format!(
        "[{}{}]",
        "█".repeat(f as usize),
        "░".repeat((bw - f) as usize)
    );
    c.text(cx - bw / 2 - 1, y + 12, &bar, p.accent, None, false);
    c.text(
        cx + bw / 2 + 3,
        y + 12,
        &format!("{pct:>3}%"),
        p.fg,
        None,
        true,
    );

    let harnesses_done = harnesses_done(stores);
    let counts = format!(
        "indexed {} · {} of {} files · {} of {} harnesses",
        plural(sessions, "session"),
        thousands(done),
        thousands(total),
        harnesses_done,
        HarnessId::ALL.len()
    );
    c.text(cx - 32, y + 13, &counts, p.faint, None, false);

    // Finished stores, then those being read (the first unread one counts as being read).
    let first_open = stores.iter().position(|s| !s.complete());
    let log: Vec<(&StoreProgress, bool)> = stores
        .iter()
        .enumerate()
        .filter(|(i, s)| s.complete() || s.done > 0 || Some(*i) == first_open)
        .map(|(_, s)| (s, !s.complete() && !finished))
        .collect();
    let room = (rows - 4 - (y + 15)).max(0) as usize;
    let vis = LOG.min(room);
    let spin = SPINNER[(app.tick % 10) as usize];
    for (i, (s, cur)) in log.iter().skip(log.len().saturating_sub(vis)).enumerate() {
        let ry = y + 15 + i as i32;
        let (mark, col) = if *cur {
            (spin, p.warn)
        } else {
            ("✓", p.good)
        };
        c.text(cx - 32, ry, mark, col, None, true);
        c.chip(cx - 30, ry, s.harness);
        c.text(
            cx - 24,
            ry,
            &clip(s.label, 40),
            if *cur { p.fg } else { p.dim },
            None,
            false,
        );
        let (right, col) = if *cur {
            ("scanning…".to_string(), p.warn)
        } else {
            (plural(s.sessions, "session"), p.dim)
        };
        c.rtext(cx + 33, ry, &right, col, None, false);
    }

    let ft = "esc  start searching now";
    let fx = cx - width(ft) / 2;
    c.text(fx, rows - 3, "esc", p.accent, None, true);
    c.text(
        fx + 5,
        rows - 3,
        "start searching now",
        p.faint,
        None,
        false,
    );
    app.hits
        .reg(fx, rows - 3, width(ft), 1, Click::Press(KeyCode::Esc));
}

/// Harnesses whose every store is read.
fn harnesses_done(stores: &[StoreProgress]) -> usize {
    let mut seen: Vec<HarnessId> = vec![];
    for s in stores {
        if !seen.contains(&s.harness) {
            seen.push(s.harness);
        }
    }
    seen.iter()
        .filter(|h| {
            stores
                .iter()
                .filter(|s| s.harness == **h)
                .all(StoreProgress::complete)
        })
        .count()
}
