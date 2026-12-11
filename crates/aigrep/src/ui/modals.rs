//! The modal stack's top modal (`drawModal`): centred over the frame dimmed toward the
//! background, `panel` fill, accent border. Clicking outside closes it.

use ratatui::crossterm::event::KeyCode;

use super::canvas::{Canvas, Rect32};
use aigrep_core::hook::{BEGIN, END};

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
        Modal::Hook => hook(c, app),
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
    let panel = Some(p.panel);
    let msg = match app.hook_added() {
        Some(rc) => format!("aig only added the shell hook to {rc}."),
        None => "Nothing was changed — aig is read-only.".into(),
    };
    c.text(b.x + 3, b.y + 2, &msg, p.dim, panel, false);
    if let Some(dir) = app.pending_cd().filter(|_| !app.exit_effects().is_empty()) {
        c.text(b.x + 3, b.y + 3, "on exit", p.dim, panel, false);
        c.text(b.x + 11, b.y + 3, &format!("cd {dir}"), p.good, panel, true);
    }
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

/// One-time setup of the shell hook: shell tabs, the rc file and the line (or the static block
/// when `aig` isn't on `PATH`), what it does.
fn hook(c: &mut Canvas, app: &mut App) {
    let b = centered(c, app, 86, 17, "One-time setup · shell hook");
    let p = c.p;
    let panel = Some(p.panel);
    let intro = "To let enter cd into a project when aig exits, add this hook to your shell:";
    c.text(b.x + 3, b.y + 2, intro, p.fg, panel, false);
    let (current, rc) = app.hook_tab();
    let rc = app.display_path(rc);
    let mut x = b.x + 3;
    let shells = app.hook_shells();
    for (i, sh) in shells.iter().enumerate() {
        let on = *sh == current;
        let label = format!(" {} ", sh.name());
        let (fg, bg) = if on {
            (p.accent, p.sel)
        } else {
            (p.dim, p.panel)
        };
        let w = c.text(x, b.y + 4, &label, fg, Some(bg), on);
        app.hits.reg(x, b.y + 4, w, 1, Click::HookShell(i));
        x += w;
        if i + 1 < shells.len() {
            c.text(x + 1, b.y + 4, "·", p.faint, panel, false);
            x += 3;
        }
    }
    let alt = Some(p.panel_alt);
    c.fill(b.x + 3, b.y + 5, b.w - 6, 3, p.panel_alt);
    c.text(b.x + 5, b.y + 5, &format!("# {rc}"), p.faint, alt, false);
    if app.aig_on_path() {
        c.text(b.x + 5, b.y + 6, &app.hook_line(), p.fg, alt, true);
    } else {
        let lines = app.hook_line().lines().count() - 2;
        let head = format!("{BEGIN} · aig() wrapper, {lines} lines · {END}");
        c.text(b.x + 5, b.y + 6, &head, p.fg, alt, true);
        let why = "aig isn't on PATH: the wrapper runs npx -y aigrep";
        c.text(b.x + 5, b.y + 7, why, p.faint, alt, false);
    }
    c.text(b.x + 3, b.y + 9, "what it does", p.dim, panel, false);
    let does = "defines a small aig() wrapper: aig writes the folder you picked";
    c.text(b.x + 17, b.y + 9, does, p.fg, panel, false);
    let then = "to a temp file, the wrapper runs cd after aig exits.";
    c.text(b.x + 17, b.y + 10, then, p.fg, panel, false);
    c.text(b.x + 3, b.y + 11, "without it", p.dim, panel, false);
    let without = "y still copies the path — you can cd yourself.";
    c.text(b.x + 17, b.y + 11, without, p.dim, panel, false);
    let append = format!("append to {rc}");
    keys(
        c,
        app,
        b.x + 3,
        b.y + 14,
        &[
            ("enter", &append, KeyCode::Enter),
            ("c", "copy line", KeyCode::Char('c')),
            ("tab", "shell", KeyCode::Tab),
            ("esc", "not now", KeyCode::Esc),
        ],
    );
}
