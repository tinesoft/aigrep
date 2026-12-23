//! Sources (`S`, the prototype's `drawSources`): a row per registered harness, then a detail
//! block for the selected one.

use aigrep_core::config::Removed;
use aigrep_core::format::{ago, bytes};
use aigrep_core::{reads, Support};
use ratatui::crossterm::event::KeyCode;
use ratatui::style::Color;

use super::canvas::{clip, width, Canvas, Rect32};
use crate::app::{App, Click, Watch};
use crate::theme::{family_name, SPINNER};
use crate::ui::text::{plural, thousands, REMOVED_GLYPH};

/// One `key  value` line of the detail block.
struct Detail {
    key: &'static str,
    value: String,
    fg: Color,
    bold: bool,
}

pub fn draw(c: &mut Canvas, app: &mut App, r: Rect32) {
    let p = c.p;
    let rows = app.sources().len();
    let found = app.sources().iter().filter(|s| s.found()).count();
    let title = format!("Sources · {rows} harness adapters · {found} found");
    c.boxed(r, Some(&title), p.accent, p.accent, true);

    removed_count(c, app, r, width(&title));

    // Columns (the prototype's offsets at 132 columns); the store column takes the slack and
    // goes away on narrow terminals.
    let store_w = r.w - 90;
    let store = (store_w >= 10).then_some((r.x + 45, store_w));
    let base = match store {
        Some((x, w)) => x + w,
        None => r.x + 42,
    };
    let (chip_x, name_x, sup_x) = (r.x + 3, r.x + 9, r.x + 30);
    let sess_x = base + 8;
    let size_x = sess_x + 9;
    let last = (size_x + 4 + 10 + 12 <= r.x + r.w).then_some(size_x + 4);
    let stat_x = last.map_or(size_x + 3, |x| x + 10);

    let hy = r.y + 1;
    let pa = Some(p.panel_alt);
    c.fill(r.x + 1, hy, r.w - 2, 1, p.panel_alt);
    c.text(chip_x, hy, "harness", p.dim, pa, false);
    c.text(sup_x, hy, "support", p.dim, pa, false);
    if let Some((x, _)) = store {
        c.text(x, hy, "store", p.dim, pa, false);
    }
    c.rtext(sess_x, hy, "sessions", p.dim, pa, false);
    c.rtext(size_x, hy, "size", p.dim, pa, false);
    if let Some(x) = last {
        c.text(x, hy, "indexed", p.dim, pa, false);
    }
    c.text(stat_x, hy, "status", p.dim, pa, false);

    let details = details(app);
    // Border, header row, bottom border; then the rule, the head line, a gap and the details.
    let detail_h = 3 + details.len() as i32;
    let table_h = (r.h - 3 - detail_h).clamp(1, rows.max(1) as i32) as usize;
    let sel = app.src.sel;
    if sel < app.src.scroll {
        app.src.scroll = sel;
    } else if sel >= app.src.scroll + table_h {
        app.src.scroll = sel + 1 - table_h;
    }
    let scroll = app.src.scroll;
    let now = app.now();
    let reindexing = app.reindexing();
    let spin = SPINNER[app.tick as usize % SPINNER.len()];

    for (i, s) in app.src.rows.iter().enumerate().skip(scroll).take(table_h) {
        let y = r.y + 2 + (i - scroll) as i32;
        let on = i == sel;
        let nf = !s.found();
        let bg = on.then_some(p.sel);
        if on {
            c.fill(r.x + 1, y, r.w - 2, 1, p.sel);
            c.put(r.x + 1, y, '▌', p.accent, bg, false);
        }
        let base_fg = if nf {
            p.faint
        } else if on {
            p.sel_fg
        } else {
            p.fg
        };
        let h = s.info.id;
        if nf {
            c.chip_faint(chip_x, y, h);
        } else {
            c.chip(chip_x, y, h);
        }
        c.text(name_x, y, s.info.name, base_fg, bg, on && !nf);
        let (dot, dot_fg) = p.support_dot(s.info.support);
        c.text(sup_x, y, dot, if nf { p.faint } else { dot_fg }, bg, false);
        c.text(
            sup_x + 2,
            y,
            s.info.support.name(),
            if nf { p.faint } else { p.dim },
            bg,
            false,
        );
        if let Some((x, w)) = store {
            let label = s.store_labels().first().copied().unwrap_or("");
            let fg = if nf { p.faint } else { p.info };
            c.text(x, y, &clip(label, w - 2), fg, bg, false);
        }
        // A harness whose stores are gone may still have removed sessions.
        let empty = nf && s.removed == 0;
        let (sessions, size, when) = if nf {
            let sessions = if empty {
                "—".to_string()
            } else {
                thousands(s.sessions)
            };
            (sessions, "—".to_string(), "—".to_string())
        } else {
            (
                thousands(s.sessions),
                bytes(s.bytes),
                s.indexed.map_or_else(|| "—".into(), |t| ago(now, t)),
            )
        };
        let sessions_fg = match (empty, on) {
            (true, _) => p.faint,
            (false, true) => p.sel_fg,
            (false, false) => p.fg,
        };
        c.rtext(sess_x, y, &sessions, sessions_fg, bg, !empty);
        c.rtext(
            size_x,
            y,
            &size,
            if nf { p.faint } else { p.dim },
            bg,
            false,
        );
        if let Some(x) = last {
            c.text(x, y, &when, if nf { p.faint } else { p.dim }, bg, false);
        }
        let (status, fg, bold) = if reindexing == Some(h) {
            (format!("{spin} indexing"), p.info, false)
        } else if nf {
            ("not found".into(), p.faint, false)
        } else if !s.warnings.is_empty() {
            ("⚠ adapter".into(), p.warn, true)
        } else {
            ("✓ ok".into(), p.good, false)
        };
        c.text(stat_x, y, &status, fg, bg, bold);
        app.hits.reg(r.x + 1, y, r.w - 2, 1, Click::SourceRow(i));
    }
    if rows > table_h {
        let more = format!("{}–{} of {rows}", scroll + 1, scroll + table_h);
        c.inset(r.x + 2, r.y + r.h - 1, &more, p.faint, false);
    }

    let sy = r.y + 2 + table_h as i32;
    c.hline(r.x + 1, sy, r.w - 2, p.border);
    let Some(s) = app.src.rows.get(sel) else {
        return;
    };
    let y = sy + 1;
    let mut x = r.x + 3;
    c.put(x, y, '▍', p.accent, None, false);
    x += 2;
    x += c.chip(x, y, s.info.id) + 1;
    x += c.text(x, y, s.info.name, p.fg, None, true) + 2;
    let support = match s.info.support {
        Support::Full => "● full support",
        Support::Partial => "◐ partial support",
        Support::Experimental => "○ experimental",
    };
    let fam = format!("{} · {support}", family_name(s.info.family));
    c.text(x, y, &fam, p.dim, None, false);
    for (i, d) in details.iter().enumerate() {
        let yy = y + 2 + i as i32;
        if yy >= r.y + r.h - 1 {
            break;
        }
        c.text(r.x + 5, yy, d.key, p.dim, None, false);
        c.text(r.x + 15, yy, &clip(&d.value, r.w - 18), d.fg, None, d.bold);
    }
    app.mark_reindex_drawn();
}

/// How many removed sessions the index keeps, at the right of the title bar, with `D` to clean
/// them up. Left out when it doesn't fit beside the title (`title_w` wide).
fn removed_count(c: &mut Canvas, app: &mut App, r: Rect32, title_w: i32) {
    let p = c.p;
    let n = app.stats.removed;
    let label = if n > 0 {
        let sessions = plural(n, "removed session");
        format!("{REMOVED_GLYPH} {sessions} kept · D clean up")
    } else if app.config().index.removed == Removed::Delete {
        "removed sessions are dropped on rescan".into()
    } else {
        "no removed sessions".into()
    };
    let x = r.x + r.w - width(&label) - 6;
    if x <= r.x + title_w + 7 {
        return;
    }
    c.inset(x, r.y, &label, p.faint, false);
    if n > 0 {
        let x = r.x + r.w - 14;
        c.put(x, r.y, 'D', p.accent, None, true);
        let press = Click::Press(KeyCode::Char('D'));
        app.hits.reg(x, r.y, width("D clean up"), 1, press);
    }
}

/// The selected harness's detail lines: store, reads, resume, note, warnings, status.
fn details(app: &App) -> Vec<Detail> {
    let p = app.palette();
    let Some(s) = app.sources().get(app.src.sel) else {
        return vec![];
    };
    let line = |key, value: String, fg, bold| Detail {
        key,
        value,
        fg,
        bold,
    };
    let mut out = vec![
        line("store", s.store_labels().join(" · "), p.fg, false),
        line("reads", reads(s.info.support).to_string(), p.fg, false),
        match s.resume() {
            Ok(cmd) => line("resume", format!("$ {cmd}"), p.fg, false),
            Err(why) => line("resume", format!("not available — {why}"), p.faint, false),
        },
    ];
    if s.removed > 0 {
        let sessions = plural(s.removed, "session");
        let text = format!(
            "{REMOVED_GLYPH} {sessions} {} no longer keeps · still searchable and readable",
            s.info.name
        );
        out.push(line("removed", text, p.fg, false));
    }
    if let Some(note) = s.note() {
        out.push(line("note", note.to_string(), p.fg, false));
    }
    if app.reindexing() == Some(s.info.id) {
        out.push(line(
            "status",
            "indexing · search already includes the rest".into(),
            p.fg,
            false,
        ));
    } else if !s.found() {
        out.push(line(
            "status",
            "store not found on this machine · aigrep checks again on every launch".into(),
            p.fg,
            false,
        ));
    } else {
        for w in &s.warnings {
            out.push(line("warning", w.to_string(), p.warn, true));
        }
        out.push(match app.watch() {
            Watch::Live => line(
                "status",
                "up to date · watched for new sessions".into(),
                p.fg,
                false,
            ),
            Watch::Polling => line(
                "status",
                "up to date · watching failed · polling every 30 s".into(),
                p.faint,
                false,
            ),
            Watch::Off => line(
                "status",
                "up to date · rescanned when aigrep starts".into(),
                p.fg,
                false,
            ),
        });
    }
    out
}
