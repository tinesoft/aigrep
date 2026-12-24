//! The modal stack's top modal (`drawModal`): centred over the frame dimmed toward the
//! background, `panel` fill, accent border. Clicking outside closes it.

use ratatui::crossterm::event::KeyCode;

use super::canvas::{clip, width, Canvas, Rect32};
use super::hit::HitRegistry;
use aigrep_core::hook::{BEGIN, END};

use aigrep_core::config::Removed;
use aigrep_core::{actions, HarnessId};

use crate::app::{App, Click, Modal, Screen};
use crate::ui::text::{plural, thousands, REMOVED_GLYPH};

/// Dims the frame, registers the backdrop and body clicks, and draws the box (`centeredBox`).
fn centered(c: &mut Canvas, app: &mut App, w: i32, h: i32, title: &str) -> Rect32 {
    let accent = c.p.accent;
    centered_in(c, app, w, h, title, accent)
}

/// [`centered`] with another border colour (the reveal modal's warn).
fn centered_in(
    c: &mut Canvas,
    app: &mut App,
    w: i32,
    h: i32,
    title: &str,
    border: ratatui::style::Color,
) -> Rect32 {
    modal_box(c, &mut app.hits, w, h, title, border)
}

/// [`centered_in`] without an [`App`] (the launch modal comes before it).
pub(super) fn modal_box(
    c: &mut Canvas,
    hits: &mut HitRegistry,
    w: i32,
    h: i32,
    title: &str,
    border: ratatui::style::Color,
) -> Rect32 {
    let p = c.p;
    let (cols, rows) = (c.cols(), c.rows());
    let (x, y) = ((cols - w) / 2, (rows - h) / 2);
    c.dim_all();
    hits.clear();
    hits.reg(0, 0, cols, rows, Click::CloseModal);
    hits.reg(x, y, w, h, Click::Nothing);
    c.fill(x, y, w, h, p.panel);
    let b = Rect32::new(x, y, w, h);
    c.boxed(b, Some(title), border, border, true);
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

/// `[k] label` buttons; a disabled one is faint and not clickable.
fn keys_off(c: &mut Canvas, app: &mut App, x: i32, y: i32, list: &[(&str, &str, KeyCode, bool)]) {
    let list = list
        .iter()
        .map(|&(k, label, code, off)| (k, label, Click::Press(code), off));
    buttons(c, &mut app.hits, x, y, list);
}

/// [`keys_off`] without an [`App`], for any click.
pub(super) fn buttons<'a>(
    c: &mut Canvas,
    hits: &mut HitRegistry,
    mut x: i32,
    y: i32,
    list: impl IntoIterator<Item = (&'a str, &'a str, Click, bool)>,
) {
    let p = c.p;
    let panel = Some(p.panel);
    for (k, label, click, off) in list {
        let x0 = x;
        let (kc, lc) = if off {
            (p.faint, p.faint)
        } else {
            (p.accent, p.fg)
        };
        x += c.text(x, y, &format!("[{k}]"), kc, panel, !off) + 1;
        x += c.text(x, y, label, lc, panel, false) + 3;
        if !off {
            hits.reg(x0, y, x - x0 - 3, 1, click);
        }
    }
}

fn local(t: chrono::DateTime<chrono::Utc>) -> chrono::DateTime<chrono::Local> {
    t.with_timezone(&chrono::Local)
}

/// `r`: the harness, the exact command, the folder and branch, where it runs.
fn resume(c: &mut Canvas, app: &mut App) {
    let Some(s) = app.target().cloned() else {
        return;
    };
    let b = centered(c, app, 84, 14, "Resume session");
    let p = c.p;
    let (panel, alt) = (Some(p.panel), Some(p.panel_alt));
    let messages = app.context_messages(&s.key).len();
    let mut x = b.x + 3;
    x += c.chip(x, b.y + 2, s.key.harness) + 1;
    x += c.text(x, b.y + 2, s.harness_name(), p.fg, panel, true) + 2;
    let when = local(s.updated).format("%Y-%m-%d %H:%M");
    let about = format!("· {when} · {}", plural(messages, "message"));
    c.text(x, b.y + 2, &about, p.dim, panel, false);

    c.text(b.x + 3, b.y + 4, "command", p.dim, panel, false);
    c.fill(b.x + 14, b.y + 4, b.w - 17, 1, p.panel_alt);
    c.text(b.x + 15, b.y + 4, "$", p.good, alt, false);
    let cmd = app.resume_line().unwrap_or_default();
    c.text(b.x + 17, b.y + 4, &clip(&cmd, b.w - 21), p.fg, alt, true);

    let dir = s.project.clone().unwrap_or_else(|| app.opts.home.clone());
    let shown = app.display_path(&dir);
    c.text(b.x + 3, b.y + 5, "in", p.dim, panel, false);
    let w = c.text(b.x + 15, b.y + 5, &shown, p.info, panel, true);
    if s.project.is_some() {
        c.text(b.x + 17 + w - 1, b.y + 5, "● exists", p.good, panel, false);
    } else {
        c.text(
            b.x + 17 + w - 1,
            b.y + 5,
            "no project recorded",
            p.faint,
            panel,
            false,
        );
    }

    c.text(b.x + 3, b.y + 6, "branch", p.dim, panel, false);
    let (branch, col) = match (
        &s.branch,
        s.project.as_deref().and_then(actions::checked_out_branch),
    ) {
        (None, _) => ("—".to_string(), p.faint),
        (Some(br), Some(cur)) if *br == cur => {
            (format!("⎇ {br} · checked out, nothing to switch"), p.fg)
        }
        (Some(br), Some(cur)) => (format!("⎇ {br} · {cur} is checked out"), p.warn),
        (Some(br), None) => (format!("⎇ {br}"), p.fg),
    };
    c.text(b.x + 15, b.y + 6, &branch, col, panel, false);
    c.text(b.x + 3, b.y + 7, "runs in", p.dim, panel, false);
    let runs = "this terminal · aigrep exits first";
    c.text(b.x + 15, b.y + 7, runs, p.fg, panel, false);

    let note = "aigrep only reads the store; the harness picks up where it stopped.";
    c.text(b.x + 3, b.y + 9, note, p.dim, panel, false);
    let no_pane = app.pane().is_none();
    if no_pane {
        let why = format!("w: {}", app.pane_why());
        c.text(b.x + 3, b.y + 10, &why, p.faint, panel, false);
    }
    keys_off(
        c,
        app,
        b.x + 3,
        b.y + 11,
        &[
            ("enter", "resume", KeyCode::Enter, false),
            ("w", "in a new pane", KeyCode::Char('w'), no_pane),
            ("c", "copy command", KeyCode::Char('c'), false),
            ("esc", "cancel", KeyCode::Esc, false),
        ],
    );
}

/// A hit whose project folder is gone: what is known, `npx aikill`, and `resume in ~` where
/// the harness allows it.
fn orphan(c: &mut Canvas, app: &mut App) {
    let Some(s) = app.target().cloned() else {
        return;
    };
    let path = s
        .project
        .as_deref()
        .map(|d| app.display_path(d))
        .unwrap_or_default();
    let info = app.target_project().cloned();
    let b = centered(c, app, 84, 17, "Project folder is gone");
    let p = c.p;
    let (panel, alt) = (Some(p.panel), Some(p.panel_alt));
    let mut x = b.x + 3;
    x += c.chip(x, b.y + 2, s.key.harness) + 1;
    x += c.text(x, b.y + 2, &path, p.bad, panel, true) + 2;
    c.text(x, b.y + 2, "✗ folder deleted", p.bad, panel, false);

    let (last, branch, sessions, harnesses) = match &info {
        Some(i) => (i.last_seen, i.branch.clone(), i.sessions, i.harnesses.len()),
        None => (s.updated, s.branch.clone(), 1, 1),
    };
    let mut seen = local(last).format("%Y-%m-%d").to_string();
    if let Some(br) = branch {
        seen.push_str(&format!(" · ⎇ {br}"));
    }
    let count = format!(
        "{} in {} · transcripts stay searchable",
        plural(sessions, "session"),
        plural(harnesses, "harness").replace("harnesss", "harnesses")
    );
    for (i, (k, v)) in [("last seen", seen), ("sessions", count)]
        .iter()
        .enumerate()
    {
        c.text(b.x + 3, b.y + 4 + i as i32, k, p.dim, panel, false);
        c.text(b.x + 14, b.y + 4 + i as i32, v, p.fg, panel, false);
    }
    let off = "cd, editor and pane need the folder, so they are off for this project.";
    c.text(b.x + 3, b.y + 7, off, p.dim, panel, false);
    c.text(
        b.x + 3,
        b.y + 9,
        "▍ clean up with aikill",
        p.accent,
        panel,
        true,
    );
    c.fill(b.x + 5, b.y + 10, b.w - 8, 1, p.panel_alt);
    c.text(b.x + 6, b.y + 10, "$", p.good, alt, false);
    c.text(b.x + 8, b.y + 10, "npx aikill", p.fg, alt, true);
    let scans = "scans every AI agent's leftovers; this project shows up among the orphans";
    c.text(b.x + 5, b.y + 11, scans, p.dim, panel, false);
    let home = app.resume_in_home();
    if let Err(why) = &home {
        c.text(
            b.x + 3,
            b.y + 13,
            &clip(why, b.w - 6),
            p.faint,
            panel,
            false,
        );
    }
    keys_off(
        c,
        app,
        b.x + 3,
        b.y + 14,
        &[
            ("a", "copy aikill command", KeyCode::Char('a'), false),
            ("r", "resume in ~", KeyCode::Char('r'), home.is_err()),
            ("y", "copy path", KeyCode::Char('y'), false),
            ("esc", "close", KeyCode::Esc, false),
        ],
    );
}

pub fn draw(c: &mut Canvas, app: &mut App, modal: Modal) {
    match modal {
        Modal::Help => help(c, app),
        Modal::Quit => quit(c, app),
        Modal::Hook => hook(c, app),
        Modal::Resume => resume(c, app),
        Modal::Orphan => orphan(c, app),
        Modal::Export => export(c, app),
        Modal::Reveal => reveal(c, app),
        Modal::Cleanup { setting } => cleanup(c, app, setting),
        Modal::Palette => palette(c, app),
    }
}

/// `⊘` and a chip with its count for each harness in `removed`, within `w` cells; the harnesses
/// that don't fit are counted.
pub(super) fn removed_chips(
    c: &mut Canvas,
    x: i32,
    y: i32,
    w: i32,
    removed: &[(HarnessId, usize)],
) {
    let p = c.p;
    let glyph = c.text(x, y, REMOVED_GLYPH, p.warn, Some(p.panel), true) + 1;
    harness_chips(c, x + glyph, y, w - glyph, removed);
}

/// As [`removed_chips`], without the `⊘`.
pub(super) fn harness_chips(
    c: &mut Canvas,
    mut x: i32,
    y: i32,
    w: i32,
    counts: &[(HarnessId, usize)],
) {
    let p = c.p;
    let panel = Some(p.panel);
    let end = x + w;
    for (i, (h, n)) in counts.iter().enumerate() {
        let n = thousands(*n);
        let left = counts.len() - i;
        let more = format!("+{left} more");
        let room = if left > 1 { width(&more) + 3 } else { 0 };
        if x + 6 + width(&n) + room > end {
            c.text(x, y, &more, p.dim, panel, false);
            return;
        }
        x += c.chip(x, y, *h) + 1;
        x += c.text(x, y, &n, p.fg, panel, false) + 3;
    }
}

/// Before the removed sessions are dropped: how many, of which harnesses, and what happens to
/// the next ones. `setting`: the `removed` setting asks, on its way to `delete`.
fn cleanup(c: &mut Canvas, app: &mut App, setting: bool) {
    let warn = c.p.warn;
    let title = if setting {
        "Delete removed sessions from now on?"
    } else {
        "Clean up removed sessions?"
    };
    let b = centered_in(c, app, 84, 15, title, warn);
    let p = c.p;
    let panel = Some(p.panel);
    let removed = app.asked_to_drop(setting);
    let n = removed.iter().map(|(_, n)| n).sum();
    c.text(b.x + 3, b.y + 2, "⚠", p.warn, panel, true);
    let what = format!("this drops {} from the index", plural(n, "removed session"));
    c.text(b.x + 5, b.y + 2, &what, p.warn, panel, true);
    removed_chips(c, b.x + 5, b.y + 4, b.w - 8, &removed);
    let gone = match n {
        1 => "Its harness no longer keeps it, so a reindex can't bring it back.",
        _ => "Their harnesses no longer keep them, so a reindex can't bring them back.",
    };
    c.text(b.x + 3, b.y + 6, gone, p.fg, panel, false);
    let export = "To keep one, open it and press x to export it first.";
    c.text(b.x + 3, b.y + 7, export, p.dim, panel, false);
    let next = if setting {
        "removed becomes \"delete\" · each rescan then drops newly removed sessions too."
    } else if app.config().index.removed == Removed::Delete {
        "removed stays \"delete\" · each rescan drops newly removed sessions too."
    } else {
        "removed stays \"keep\" · sessions removed from now on are kept."
    };
    c.text(b.x + 3, b.y + 9, next, p.dim, panel, false);
    if !setting {
        let shell = "from the shell: aigrep index --prune";
        c.text(b.x + 3, b.y + 10, shell, p.faint, panel, false);
    }
    let drop = format!("drop {}", plural(n, "session"));
    keys(
        c,
        app,
        b.x + 3,
        b.y + 12,
        &[
            ("enter", &drop, KeyCode::Enter),
            (
                "esc",
                if n == 1 { "keep it" } else { "keep them" },
                KeyCode::Esc,
            ),
        ],
    );
}

/// The command palette (the prototype's `palette` modal): the filter line, then one row per
/// matching command with its key on the right.
fn palette(c: &mut Canvas, app: &mut App) {
    let (w, h) = (66, 28);
    let b = centered(c, app, w, h, "Command Palette");
    let p = c.p;
    let panel = Some(p.panel);
    let query = app.palette_state().query.clone();
    let cmds = app.palette_commands();
    c.text(b.x + 3, b.y + 2, "›", p.accent, panel, true);
    if query.is_empty() {
        c.text(b.x + 5, b.y + 2, "type to filter…", p.faint, panel, false);
    } else {
        let end = b.x + 5 + c.text(b.x + 5, b.y + 2, &query, p.fg, panel, true);
        if app.tick % 8 < 5 {
            c.put(end, b.y + 2, ' ', p.panel, Some(p.accent), false);
        }
    }
    c.rtext(
        b.x + w - 4,
        b.y + 2,
        &format!("{} commands", cmds.len()),
        p.faint,
        panel,
        false,
    );
    c.hline(b.x + 2, b.y + 3, w - 4, p.border);
    if cmds.is_empty() {
        c.text(b.x + 3, b.y + 4, "no command matches", p.dim, panel, false);
        return;
    }
    let vis = (h - 6) as usize;
    let sel = app.palette_state().sel.min(cmds.len() - 1);
    let start = (sel + 1).saturating_sub(vis);
    for (k, (label, key, _)) in cmds.iter().enumerate().skip(start).take(vis) {
        let y = b.y + 4 + (k - start) as i32;
        let on = k == sel;
        let bg = if on { Some(p.sel) } else { panel };
        if on {
            c.fill(b.x + 1, y, w - 2, 1, p.sel);
            c.put(b.x + 1, y, '▌', p.accent, bg, false);
        }
        c.text(b.x + 3, y, label, if on { p.sel_fg } else { p.fg }, bg, on);
        c.rtext(b.x + w - 4, y, key, p.accent, bg, true);
        app.hits.reg(b.x + 1, y, w - 2, 1, Click::PaletteRow(k));
    }
    if start > 0 {
        c.put(b.x + w - 2, b.y + 4, '▲', p.faint, panel, false);
    }
    if start + vis < cmds.len() {
        c.put(b.x + w - 2, b.y + h - 3, '▼', p.faint, panel, false);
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
            ("o", "sort: relevance·newest·oldest"),
        ],
    ),
    (
        "Read",
        &[
            ("v space", "open transcript"),
            ("S", "sources"),
            ("H", "start screen"),
            ("esc", "back"),
        ],
    ),
];

const HELP_RIGHT: [Group; 3] = [
    (
        "Act on a hit",
        &[
            ("enter", "cd into the project on exit"),
            ("r", "resume in its harness"),
            ("e", "open folder in $EDITOR"),
            ("w", "open folder in a new pane"),
            ("y", "copy path"),
            ("c", "copy nearest code block"),
            ("p", "copy the prompt"),
            ("x", "export to Markdown"),
        ],
    ),
    (
        "Look",
        &[
            (": `", "command palette"),
            ("s", "settings"),
            ("t", "dark / light"),
            ("A", "accent: teal·indigo·amber"),
            ("R", "reveal a redacted secret"),
            ("ctrl-r", "replay the indexing splash"),
            ("?", "this help"),
            ("q", "quit"),
        ],
    ),
    (
        "Facets",
        &[
            ("key:value", "harness · role · after · before"),
            ("", "project · branch · model · removed"),
            ("removed:", "yes only removed · no leaves out"),
        ],
    ),
];

fn help(c: &mut Canvas, app: &mut App) {
    let b = centered(c, app, 104, 28, "aigrep · keys");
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
        Some(rc) => format!("aigrep only added the shell hook to {rc}."),
        None => "Nothing was changed — aigrep is read-only.".into(),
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
/// when `aigrep` isn't on `PATH`), what it does.
fn hook(c: &mut Canvas, app: &mut App) {
    let b = centered(c, app, 86, 17, "One-time setup · shell hook");
    let p = c.p;
    let panel = Some(p.panel);
    let intro = "To let enter cd into a project when aigrep exits, add this hook to your shell:";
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
    if app.aigrep_on_path() {
        c.text(b.x + 5, b.y + 6, &app.hook_line(), p.fg, alt, true);
    } else {
        let lines = app.hook_line().lines().count() - 2;
        let head = format!("{BEGIN} · aigrep() wrapper, {lines} lines · {END}");
        c.text(b.x + 5, b.y + 6, &head, p.fg, alt, true);
        let why = "aigrep isn't on PATH: the wrapper runs npx -y @aigrep/cli";
        c.text(b.x + 5, b.y + 7, why, p.faint, alt, false);
    }
    c.text(b.x + 3, b.y + 9, "what it does", p.dim, panel, false);
    let does = "defines an aigrep() wrapper: aigrep writes the folder you picked";
    c.text(b.x + 17, b.y + 9, does, p.fg, panel, false);
    let then = "to a temp file, the wrapper runs cd after aigrep exits.";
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

/// `x`: the session, the file, the options and a preview of the first message.
fn export(c: &mut Canvas, app: &mut App) {
    let b = centered(c, app, 84, 17, "Export session to Markdown");
    let p = c.p;
    let panel = Some(p.panel);
    let ex = app.export_state().clone();
    let Some(s) = ex.session() else { return };
    c.text(b.x + 3, b.y + 2, "session", p.dim, panel, false);
    let x = b.x + 14 + c.chip(b.x + 14, b.y + 2, s.key.harness) + 1;
    let project = s
        .project
        .as_deref()
        .map_or_else(|| "(no project)".into(), |d| app.display_path(d));
    let line = format!(
        "{project} · {} · {}",
        plural(ex.message_count(), "message"),
        plural(ex.hit_count(), "hit")
    );
    c.text(
        x,
        b.y + 2,
        &clip(&line, b.x + b.w - 3 - x),
        p.fg,
        panel,
        false,
    );
    c.text(b.x + 3, b.y + 3, "file", p.dim, panel, false);
    let file = app
        .export_path()
        .map(|f| app.display_path(&f))
        .unwrap_or_default();
    c.text(
        b.x + 14,
        b.y + 3,
        &clip(&file, b.w - 17),
        p.info,
        panel,
        true,
    );
    let hits = format!("bold every hit for \"{}\"", app.export_query());
    let labels = [
        "include tool calls (collapsed to one line)",
        "include shell output",
        "keep secrets redacted",
        hits.as_str(),
        "add YAML front matter (harness, model, branch)",
    ];
    for (i, label) in labels.iter().enumerate() {
        let y = b.y + 5 + i as i32;
        let (on, v) = (i == ex.sel, ex.get(i));
        let bg = if on { p.sel } else { p.panel };
        if on {
            c.fill(b.x + 1, y, b.w - 2, 1, p.sel);
            c.put(b.x + 1, y, '▸', p.accent, Some(p.sel), true);
        }
        let (mark, col) = if v {
            ("[✓]", p.accent)
        } else {
            ("[ ]", p.faint)
        };
        c.text(b.x + 3, y, mark, col, Some(bg), v);
        let clear = i == 2 && !v;
        let label = clip(label, b.w - 10);
        let w = c.text(
            b.x + 7,
            y,
            &label,
            if clear { p.warn } else { p.fg },
            Some(bg),
            false,
        );
        if clear {
            let warn = "⚠ secrets will be written in clear text";
            c.text(b.x + 8 + w, y, warn, p.warn, Some(bg), false);
        }
        app.hits.reg(b.x + 1, y, b.w - 2, 1, Click::ExportOption(i));
    }
    c.text(b.x + 3, b.y + 11, "preview  ", p.dim, panel, false);
    let (head, body) = &ex.preview;
    c.text(b.x + 12, b.y + 11, &clip(head, b.w - 15), p.fg, panel, true);
    c.text(
        b.x + 12,
        b.y + 12,
        &clip(body, b.w - 15),
        p.dim,
        panel,
        false,
    );
    keys(
        c,
        app,
        b.x + 3,
        b.y + 14,
        &[
            ("enter", "export", KeyCode::Enter),
            ("space", "toggle", KeyCode::Char(' ')),
            ("esc", "cancel", KeyCode::Esc),
        ],
    );
}

/// The reveal modal, opened by turning redaction off in Settings: every session, not one.
fn redaction_off(c: &mut Canvas, app: &mut App, b: Rect32) {
    let p = c.p;
    let panel = Some(p.panel);
    c.text(b.x + 3, b.y + 2, "⚠", p.warn, panel, true);
    let what = "redaction off · the Reader will show every secret in clear text";
    c.text(b.x + 5, b.y + 2, what, p.warn, panel, true);
    let previews = "Result previews stay redacted: the index never stores secrets.";
    c.text(b.x + 3, b.y + 4, previews, p.dim, panel, false);
    let scrollback = "Revealing shows them on screen and in your terminal scrollback.";
    c.text(b.x + 3, b.y + 7, scrollback, p.fg, panel, false);
    let never = "aigrep never writes them anywhere; the status bar says redaction off.";
    c.text(b.x + 3, b.y + 8, never, p.dim, panel, false);
    keys(
        c,
        app,
        b.x + 3,
        b.y + 11,
        &[
            ("enter", "reveal", KeyCode::Enter),
            ("esc", "keep hidden", KeyCode::Esc),
        ],
    );
}

/// `R`: which message holds the secret, the redacted value, and the scrollback warning.
fn reveal(c: &mut Canvas, app: &mut App) {
    let warn = c.p.warn;
    let b = centered_in(c, app, 84, 14, "Reveal redacted secret?", warn);
    let p = c.p;
    let panel = Some(p.panel);
    if app.screen() == Screen::Settings {
        return redaction_off(c, app, b);
    }
    let Some(rv) = app.reveal_preview().cloned() else {
        return;
    };
    c.text(b.x + 3, b.y + 2, "⚠", p.warn, panel, true);
    let what = if rv.values > 0 {
        let value = if rv.values == 1 { "value" } else { "values" };
        format!("this session holds {} redacted {value}", rv.values)
    } else {
        format!(
            "this session has {} cut at 64 KB",
            plural(rv.truncated, "message")
        )
    };
    c.text(b.x + 5, b.y + 2, &what, p.warn, panel, true);
    let x = b.x + 3 + c.chip(b.x + 3, b.y + 4, rv.harness) + 1;
    let at = format!("{} · {}", rv.project, rv.at);
    c.text(
        x,
        b.y + 4,
        &clip(&at, b.x + b.w - 3 - x),
        p.dim,
        panel,
        false,
    );
    if let Some((var, value)) = &rv.token {
        let alt = Some(p.panel_alt);
        c.fill(b.x + 3, b.y + 5, b.w - 6, 1, p.panel_alt);
        let w = c.text(b.x + 4, b.y + 5, var, p.fg, alt, false);
        c.text(
            b.x + 4 + w,
            b.y + 5,
            &clip(value, b.w - 10 - w),
            p.warn,
            alt,
            false,
        );
    }
    let scrollback = "Revealing shows it on screen and in your terminal scrollback.";
    c.text(b.x + 3, b.y + 7, scrollback, p.fg, panel, false);
    let never = "aigrep never writes it anywhere; redaction returns when you leave the session.";
    c.text(b.x + 3, b.y + 8, never, p.dim, panel, false);
    keys(
        c,
        app,
        b.x + 3,
        b.y + 11,
        &[
            ("enter", "reveal", KeyCode::Enter),
            ("esc", "keep hidden", KeyCode::Esc),
        ],
    );
}
