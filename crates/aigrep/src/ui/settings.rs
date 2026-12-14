//! Settings (`s`, the prototype's `drawSettings`): the settings by section on the left, then a
//! right rail with the About box and the `config.toml` preview.

use aigrep_core::config::Line;

use super::canvas::{clip, width, Canvas, Rect32};
use crate::app::settings::{entries, Entry, Tone};
use crate::app::{App, Click};

/// The list's width (the prototype's 76 columns at 132), and the value column inside it.
const LIST_W: i32 = 76;
const VALUE_X: i32 = 34;
/// The About box's height; the preview takes the rest of the rail.
const ABOUT_H: i32 = 12;

pub fn draw(c: &mut Canvas, app: &mut App, r: Rect32) {
    let lw = LIST_W.min(r.w - 32).max(VALUE_X + 12);
    list(c, app, Rect32::new(r.x, r.y, lw, r.h));
    let rail = Rect32::new(r.x + lw + 2, r.y, r.w - lw - 2, r.h);
    if rail.w >= 20 {
        about(c, app, Rect32::new(rail.x, rail.y, rail.w, ABOUT_H));
        preview(
            c,
            app,
            Rect32::new(rail.x, rail.y + ABOUT_H + 1, rail.w, rail.h - ABOUT_H - 1),
        );
    }
}

fn list(c: &mut Canvas, app: &mut App, r: Rect32) {
    let p = c.p;
    c.boxed(r, Some("Settings"), p.accent, p.accent, true);
    // Lines: a gap before every section but the first, its heading, its rows.
    let mut lines: Vec<Option<(usize, Entry)>> = vec![];
    let mut row = 0;
    for e in entries() {
        match e {
            Entry::Section(_) => {
                if !lines.is_empty() {
                    lines.push(None);
                }
                lines.push(Some((0, e)));
            }
            Entry::Row(_) => {
                lines.push(Some((row, e)));
                row += 1;
            }
        }
    }
    let sel = app.settings.sel;
    let at = lines
        .iter()
        .position(|l| matches!(l, Some((i, Entry::Row(_))) if *i == sel))
        .unwrap_or(0);
    let vis = (r.h - 3).max(1) as usize;
    if at < app.settings.scroll {
        // Show the section heading above the first row too.
        app.settings.scroll = at.saturating_sub(1);
    } else if at >= app.settings.scroll + vis {
        app.settings.scroll = at + 1 - vis;
    }
    let scroll = app.settings.scroll;
    for (j, line) in lines.iter().enumerate().skip(scroll).take(vis) {
        let y = r.y + 2 + (j - scroll) as i32;
        match line {
            None => {}
            Some((_, Entry::Section(name))) => {
                c.text(r.x + 3, y, &format!("▍ {name}"), p.accent, None, true);
                let x = r.x + 6 + width(name);
                c.hline(x, y, r.x + r.w - 3 - x, p.border);
            }
            Some((i, Entry::Row(s))) => {
                let on = *i == sel;
                let bg = on.then_some(p.sel);
                if on {
                    c.fill(r.x + 1, y, r.w - 2, 1, p.sel);
                    c.put(r.x + 2, y, '▸', p.accent, bg, true);
                }
                let label_fg = if on { p.sel_fg } else { p.fg };
                c.text(r.x + 4, y, s.label, label_fg, bg, on);
                let v = (s.value)(app);
                let vx = r.x + VALUE_X;
                let off = match v.tone {
                    Tone::Off => Some(p.faint),
                    Tone::OffWarn => Some(p.warn),
                    _ => None,
                };
                if on {
                    let fg = match v.tone {
                        Tone::Choice => p.accent,
                        Tone::On => p.good,
                        _ => off.unwrap_or(p.accent),
                    };
                    let text = clip(&v.text, r.x + r.w - 3 - vx);
                    c.put(vx - 2, y, '◂', p.dim, bg, false);
                    c.text(vx, y, &text, fg, bg, true);
                    c.put(vx + width(&text) + 1, y, '▸', p.dim, bg, false);
                } else {
                    let text = clip(&v.text, r.x + r.w - 2 - vx);
                    c.text(vx, y, &text, off.unwrap_or(p.dim), bg, false);
                }
                app.hits.reg(r.x + 1, y, r.w - 2, 1, Click::SettingRow(*i));
            }
        }
    }
    if scroll > 0 {
        c.put(r.x + r.w - 3, r.y + 2, '▲', p.faint, None, false);
    }
    if scroll + vis < lines.len() {
        c.put(r.x + r.w - 3, r.y + r.h - 2, '▼', p.faint, None, false);
    }
}

fn about(c: &mut Canvas, app: &App, r: Rect32) {
    let p = c.p;
    c.boxed(r, Some("About this setting"), p.border, p.fg, false);
    let Some(s) = app.setting() else { return };
    let w = r.w - 6;
    let v = (s.value)(app);
    c.text(r.x + 3, r.y + 2, &clip(s.label, w), p.accent, None, true);
    let current = format!("current: {}", v.text);
    c.text(r.x + 3, r.y + 3, &clip(&current, w), p.dim, None, false);
    for (i, l) in wrap(s.desc, w).iter().take(6).enumerate() {
        c.text(r.x + 3, r.y + 5 + i as i32, l, p.fg, None, false);
    }
}

fn preview(c: &mut Canvas, app: &mut App, r: Rect32) {
    let p = c.p;
    let title = app.display_path(&app.opts.config_path);
    c.boxed(r, Some(&title), p.border, p.fg, false);
    let mut lines = app.config().lines();
    if app.config().editor().is_none() {
        // Unset, `e` falls back to the environment: say so where the key would be.
        let unset = Line::Entry {
            path: "editor".into(),
            name: "# editor".into(),
            value: "$VISUAL / $EDITOR".into(),
        };
        lines.splice(0..0, [unset, Line::Blank]);
    }
    let key = app.setting().and_then(|s| s.key);
    let at = lines
        .iter()
        .position(|l| matches!(l, Line::Entry { path, .. } if key == Some(path.as_str())))
        .unwrap_or(0);
    let vis = (r.h - 3).max(1) as usize;
    let start = at
        .saturating_sub(vis / 2)
        .min(lines.len().saturating_sub(vis));
    for (i, line) in lines.iter().skip(start).take(vis).enumerate() {
        let y = r.y + 2 + i as i32;
        let x = r.x + 3;
        match line {
            Line::Blank => {}
            Line::Table(t) => {
                c.text(x, y, &format!("[{t}]"), p.warn, None, false);
            }
            Line::Entry { path, name, value } => {
                let on = key == Some(path.as_str());
                let bg = on.then_some(p.sel);
                if on {
                    c.fill(r.x + 1, y, r.w - 2, 1, p.sel);
                }
                let nx = x + c.text(x, y, name, if on { p.sel_fg } else { p.dim }, bg, on);
                c.text(nx, y, " = ", p.faint, bg, false);
                let plain = value == "true"
                    || value == "false"
                    || value.chars().all(|ch| ch.is_ascii_digit());
                let fg = if plain { p.info } else { p.good };
                let room = r.x + r.w - 4 - (nx + 3);
                c.text(nx + 3, y, &clip(value, room), fg, bg, false);
            }
        }
    }
    if start > 0 {
        c.put(r.x + r.w - 3, r.y + 2, '▲', p.faint, None, false);
    }
    if start + vis < lines.len() {
        c.put(r.x + r.w - 3, r.y + r.h - 2, '▼', p.faint, None, false);
    }
}

/// `text` broken into lines of at most `w` cells, at spaces.
fn wrap(text: &str, w: i32) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let mut line = String::new();
    for word in text.split_whitespace() {
        if !line.is_empty() && width(&line) + 1 + width(word) > w {
            out.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() {
        out.push(line);
    }
    out
}
