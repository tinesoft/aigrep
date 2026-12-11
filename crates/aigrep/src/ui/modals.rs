//! The modal stack's top modal (`drawModal`): centred over the frame dimmed toward the
//! background, `panel` fill, accent border. Clicking outside closes it.

use ratatui::crossterm::event::KeyCode;

use super::canvas::{Canvas, Rect32};
use crate::app::{App, Click, Modal};

/// Dims the frame, registers the backdrop and body clicks, and draws the box (`centeredBox`).
fn centered(c: &mut Canvas, app: &mut App, w: i32, h: i32, title: &str) -> Rect32 {
    let p = c.p;
    let (cols, rows) = (c.cols(), c.rows());
    let (x, y) = ((cols - w) / 2, (rows - h) / 2);
    c.dim_all();
    app.hits.clear();
    app.hits.reg(0, 0, cols, rows, Click::CloseModal);
    app.hits.reg(x, y, w, h, Click::Nothing);
    c.fill(x, y, w, h, p.panel);
    let b = Rect32::new(x, y, w, h);
    c.boxed(b, Some(title), p.accent, p.accent, true);
    b
}

/// `[k] label` buttons, each clickable.
fn keys(c: &mut Canvas, app: &mut App, mut x: i32, y: i32, list: &[(&str, &str, KeyCode)]) {
    let p = c.p;
    let panel = Some(p.panel);
    for (k, label, code) in list {
        let x0 = x;
        x += c.text(x, y, &format!("[{k}]"), p.accent, panel, true) + 1;
        x += c.text(x, y, label, p.fg, panel, false) + 3;
        app.hits.reg(x0, y, x - x0 - 3, 1, Click::Press(*code));
    }
}

pub fn draw(c: &mut Canvas, app: &mut App, modal: Modal) {
    match modal {
        Modal::Help => help(c, app),
        Modal::Quit => quit(c, app),
    }
}

type Group = (&'static str, &'static [(&'static str, &'static str)]);

const HELP_LEFT: [Group; 3] = [
    (
        "Search",
        &[
            ("/", "focus the query"),
            ("tab", "literal → regex → fuzzy"),
            ("ctrl-u", "clear query"),
            ("f", "facets"),
            ("esc", "empty query → start"),
        ],
    ),
    (
        "Move",
        &[
            ("1–4", "results · split · tree · timeline"),
            ("j/k ↑↓", "move"),
            ("h/l", "collapse / expand"),
            ("n/N", "next / previous hit"),
            ("g", "group: harness·project·day·none"),
            ("s", "sort: relevance·newest·oldest"),
        ],
    ),
    (
        "Read",
        &[
            ("v space", "open transcript"),
            ("i", "sources"),
            ("esc", "back"),
        ],
    ),
];

const HELP_RIGHT: [Group; 2] = [
    (
        "Act on a hit",
        &[
            ("enter", "cd into the project on exit"),
            ("r", "resume in its harness"),
            ("e", "open folder in $EDITOR"),
            ("o", "open folder in a new pane"),
            ("y", "copy path"),
            ("c", "copy nearest code block"),
            ("p", "copy the prompt"),
            ("x", "export to Markdown"),
        ],
    ),
    (
        "Look",
        &[
            ("t", "dark / light"),
            ("T", "accent: teal·indigo·amber"),
            ("R", "reveal a redacted secret"),
            ("ctrl-r", "replay the indexing splash"),
            ("?", "this help"),
            ("q", "quit"),
        ],
    ),
];

fn help(c: &mut Canvas, app: &mut App) {
    let b = centered(c, app, 104, 26, "aigrep · keys");
    let p = c.p;
    let panel = Some(p.panel);
    let column = |c: &mut Canvas, x: i32, groups: &[Group]| {
        let mut y = b.y + 2;
        for (g, rows) in groups {
            c.text(x, y, &format!("▍ {g}"), p.accent, panel, true);
            y += 1;
            for (k, d) in rows.iter() {
                c.text(x + 2, y, k, p.fg, panel, true);
                c.text(x + 13, y, d, p.dim, panel, false);
                y += 1;
            }
            y += 1;
        }
    };
    column(c, b.x + 3, &HELP_LEFT);
    column(c, b.x + 54, &HELP_RIGHT);
}

fn quit(c: &mut Canvas, app: &mut App) {
    let b = centered(c, app, 56, 8, "Quit aigrep?");
    let p = c.p;
    let msg = "Nothing was changed — aig is read-only.";
    c.text(b.x + 3, b.y + 2, msg, p.dim, Some(p.panel), false);
    keys(
        c,
        app,
        b.x + 3,
        b.y + 5,
        &[
            ("q", "quit", KeyCode::Char('q')),
            ("esc", "stay", KeyCode::Esc),
        ],
    );
}
