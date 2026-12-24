//! The launch modal (the prototype's `rebuild` and `rebuildExport`), over the splash's art:
//! nothing is indexing yet.

use aigrep_core::{AtStake, DroppedSessions};
use ratatui::crossterm::event::KeyCode;
use ratatui::Frame;

use super::canvas::{clip, width, Canvas};
use super::modals::{buttons, harness_chips, modal_box, removed_chips};
use super::splash;
use crate::app::rebuild::{counted, Folder, RebuildPrompt};
use crate::app::Click;
use crate::ui::text::{plural, thousands};

pub fn draw(prompt: &mut RebuildPrompt, frame: &mut Frame) {
    prompt.hits.clear();
    let Some(mut c) = super::canvas(frame, prompt.palette) else {
        return;
    };
    let c = &mut c;
    splash::head(c);
    match (prompt.at_stake.clone(), prompt.folder.clone()) {
        (AtStake::Unreadable(why), _) => unreadable(c, prompt, &why),
        (AtStake::Sessions(sessions), None) => dropped(c, prompt, &sessions),
        (AtStake::Sessions(sessions), Some(folder)) => export(c, prompt, &sessions, &folder),
    }
}

const QUITTING: &str = "Quitting leaves the index as it is; aigrep asks again at the next launch.";

fn dropped(c: &mut Canvas, prompt: &mut RebuildPrompt, sessions: &DroppedSessions) {
    let p = c.p;
    let panel = Some(p.panel);
    let title = format!(
        "Index format changed · rebuilding drops {}",
        counted(sessions)
    );
    // Two rows more when some can't be read.
    let unread_rows = if sessions.unreadable > 0 { 2 } else { 0 };
    let b = modal_box(c, &mut prompt.hits, 88, 17 + unread_rows, &title, p.warn);
    let x = b.x + 3;
    let why = [
        "This version of aigrep writes a new index format, so it rebuilds the index from",
        if sessions.unreadable == 0 {
            "the stores. They no longer hold these sessions, so a rebuild can't bring them back."
        } else {
            "the stores. They don't give these sessions now, so a rebuild can't bring them back."
        },
    ];
    for (i, line) in why.iter().enumerate() {
        c.text(x, b.y + 2 + i as i32, line, p.fg, panel, false);
    }
    c.text(x, b.y + 5, "dropped", p.dim, panel, false);
    removed_chips(c, b.x + 14, b.y + 5, b.w - 17, &sessions.by_harness);
    c.text(x, b.y + 6, "rebuilt", p.dim, panel, false);
    let others = format!(
        "{}, read again from their stores",
        plural(sessions.others, "session")
    );
    c.text(b.x + 14, b.y + 6, &others, p.fg, panel, false);
    if sessions.unreadable > 0 {
        c.text(x, b.y + 7, "unread", p.dim, panel, false);
        let harnesses = &sessions.unreadable_by_harness;
        harness_chips(c, b.x + 14, b.y + 7, b.w - 17, harnesses);
        let why = match sessions.unreadable {
            1 => "its store can't be read now: fix that first to keep it",
            _ => "their stores can't be read now: fix that first to keep them",
        };
        c.text(b.x + 14, b.y + 8, why, p.warn, panel, false);
    }
    let y = b.y + unread_rows;
    c.text(x, y + 8, "▍ keep a copy", p.accent, panel, true);
    let copy = [
        &format!(
            "export writes each {} to its own Markdown file, secrets redacted,",
            sessions.noun()
        ),
        "then rebuilds. You pick the folder next.",
    ];
    for (i, line) in copy.iter().enumerate() {
        c.text(b.x + 5, y + 9 + i as i32, line, p.dim, panel, false);
    }
    c.text(x, y + 12, QUITTING, p.dim, panel, false);
    let press = |k| Click::Press(k);
    let list = [
        (
            "enter",
            "export, then rebuild",
            press(KeyCode::Enter),
            false,
        ),
        (
            "r",
            "rebuild without exporting",
            press(KeyCode::Char('r')),
            false,
        ),
        ("q", "quit", press(KeyCode::Char('q')), false),
    ];
    buttons(c, &mut prompt.hits, x, y + 14, list);
}

/// The index is damaged: nothing to count, nothing to export.
fn unreadable(c: &mut Canvas, prompt: &mut RebuildPrompt, why: &str) {
    let p = c.p;
    let panel = Some(p.panel);
    let title = "Index can't be read · rebuilding starts it over";
    let b = modal_box(c, &mut prompt.hits, 88, 13, title, p.warn);
    let x = b.x + 3;
    let lines = [
        "The index is damaged, so aigrep can't tell whether it holds removed sessions, and",
        "can't export them. A rebuild can't bring back what the stores no longer hold.",
    ];
    for (i, line) in lines.iter().enumerate() {
        c.text(x, b.y + 2 + i as i32, line, p.fg, panel, false);
    }
    c.text(x, b.y + 5, "error", p.dim, panel, false);
    c.text(b.x + 14, b.y + 5, &clip(why, b.w - 17), p.bad, panel, false);
    c.text(x, b.y + 6, "rebuilt", p.dim, panel, false);
    let rebuilt = "every session your stores still hold";
    c.text(b.x + 14, b.y + 6, rebuilt, p.fg, panel, false);
    c.text(x, b.y + 8, QUITTING, p.dim, panel, false);
    let list = [
        ("r", "rebuild", Click::Press(KeyCode::Char('r')), false),
        ("q", "quit", Click::Press(KeyCode::Char('q')), false),
    ];
    buttons(c, &mut prompt.hits, x, b.y + 10, list);
}

fn export(c: &mut Canvas, prompt: &mut RebuildPrompt, sessions: &DroppedSessions, folder: &Folder) {
    let p = c.p;
    let (panel, alt) = (Some(p.panel), Some(p.panel_alt));
    let title = format!("Export {} to a folder", counted(sessions));
    let b = modal_box(c, &mut prompt.hits, 84, 14, &title, p.accent);
    let x = b.x + 3;
    c.text(x, b.y + 2, "folder", p.dim, panel, false);
    c.fill(b.x + 13, b.y + 2, b.w - 16, 1, p.panel_alt);
    let shown = clip_start(&folder.typed, b.w - 19);
    let end = b.x + 14 + c.text(b.x + 14, b.y + 2, &shown, p.info, alt, true);
    if prompt.tick % 8 < 5 && folder.written.is_none() {
        c.put(end, b.y + 2, ' ', p.panel_alt, Some(p.accent), false);
    }
    match (&folder.error, folder.written) {
        (_, Some(written)) => {
            let line = format!(
                "writing · {} of {}",
                thousands(written),
                plural(sessions.count(), "file")
            );
            c.text(b.x + 14, b.y + 3, &line, p.accent, panel, true);
        }
        (Some(e), None) => {
            // The design's one line, and the free row below it for a longer reason.
            for (i, line) in two_lines(&format!("✗ {e}"), b.w - 17).iter().enumerate() {
                c.text(b.x + 14, b.y + 3 + i as i32, line, p.bad, panel, false);
            }
        }
        (None, None) => {
            let created = "created if it doesn't exist";
            c.text(b.x + 14, b.y + 3, created, p.faint, panel, false);
        }
    }
    c.text(x, b.y + 5, "writes", p.dim, panel, false);
    let writes = format!(
        "{} · secrets redacted · YAML front matter",
        plural(sessions.count(), "Markdown file")
    );
    c.text(b.x + 14, b.y + 5, &writes, p.fg, panel, false);
    if let Some(name) = &sessions.file_name {
        c.text(x, b.y + 6, "like", p.dim, panel, false);
        let name = clip(name, b.w - 17);
        c.text(b.x + 14, b.y + 6, &name, p.fg, panel, false);
    }
    let only = "The rebuild starts only once every file is written.";
    c.text(x, b.y + 8, only, p.dim, panel, false);
    if folder.written.is_some() {
        let quit = Click::Press(KeyCode::Char('q'));
        let list = [("ctrl-c", "quit, rebuilding nothing", quit, false)];
        return buttons(c, &mut prompt.hits, x, b.y + 11, list);
    }
    let list = [
        (
            "enter",
            "export and rebuild",
            Click::Press(KeyCode::Enter),
            folder.is_blank(),
        ),
        ("ctrl-u", "clear", Click::ClearFolder, false),
        ("esc", "back", Click::Press(KeyCode::Esc), false),
    ];
    buttons(c, &mut prompt.hits, x, b.y + 11, list);
}

/// `s`, or its end after a `…` when it is longer than `w` cells.
fn clip_start(s: &str, w: i32) -> String {
    let n = width(s);
    if n <= w {
        return s.to_string();
    }
    let tail: String = s.chars().skip((n - w + 1) as usize).collect();
    format!("…{tail}")
}

/// `s` on one line of `w` cells, or on two, broken at a space if it can, the second one clipped.
fn two_lines(s: &str, w: i32) -> Vec<String> {
    if width(s) <= w {
        return vec![s.to_string()];
    }
    let fits = s.char_indices().take(w as usize + 1);
    // The first space follows the `✗`: no place to break.
    let space = fits.clone().filter(|(_, ch)| *ch == ' ').skip(1).last();
    let at = space.or(fits.last()).map_or(0, |(i, _)| i);
    vec![s[..at].to_string(), clip(s[at..].trim_start(), w)]
}
