//! The Start screen (`drawHome`): lens art, wordmark, the big search box, the facet cheat line,
//! the try / saved / recent suggestions and the "browse everything" shortcuts.

use aigrep_core::MatchMode;

use super::canvas::{clip, width, Canvas, Rect32};
use super::chrome::{mode_chip, MODES};
use super::text;
use crate::app::{App, Click, Outcome, SuggestionColumn, DEFAULT_QUERY};
use crate::ui::text::{coverage_pct, plural};

/// The lens logo (`lensArt()`).
pub const LENS: [&str; 5] = [
    "  ╭─────────────╮",
    " ╭╯  ◉   ▲   ◉  ╰╮",
    " ╰╮    ▁▁▁▁▁    ╭╯",
    "  ╰─────────────╯▙",
    "                  ▜▙",
];

pub fn draw_art(c: &mut Canvas, x: i32, y: i32) {
    let p = c.p;
    for (j, line) in LENS.iter().enumerate() {
        for (i, ch) in line.chars().enumerate() {
            if ch == ' ' {
                continue;
            }
            let (col, bold) = match ch {
                '◉' | '▲' => (p.accent, true),
                '▁' => (p.fg, false),
                '▙' | '▜' => (p.accent, false),
                _ => (p.dim, false),
            };
            c.put(x + i as i32, y + j as i32, ch, col, None, bold);
        }
    }
}

pub fn draw(c: &mut Canvas, app: &mut App) {
    let p = c.p;
    let (cols, rows) = (c.cols(), c.rows());
    let cx = cols / 2;
    // Below 36 rows the art, wordmark and tagline give way to the search box.
    let top = if rows >= 36 { 0 } else { -10 };
    if top == 0 {
        draw_art(c, cx - 10, 3);
        let wm = "a i g r e p";
        c.text(cx - width(wm) / 2, 9, wm, p.accent, None, true);
        let tg = "search everything you ever asked your AI agents";
        c.text(cx - width(tg) / 2, 10, tg, p.dim, None, false);
    }

    let panel = p.panel;
    let bw = 108.min(cols - 6);
    let (bx, by, bh) = (cx - bw / 2, 13 + top, 7);
    c.fill(bx, by, bw, bh, panel);
    let n = app.stats.harnesses.len();
    // Typing (accent box, cursor) vs not typing (plain box: single keys are shortcuts).
    let foc = app.focus;
    let bc = if foc { p.accent } else { p.border };
    let title = format!(
        "search {} · {} {}{}",
        plural(app.stats.sessions, "session"),
        n,
        if n == 1 { "harness" } else { "harnesses" },
        if foc { " · typing" } else { "" }
    );
    c.boxed(
        Rect32::new(bx, by, bw, bh),
        Some(&title),
        bc,
        if foc { p.accent } else { p.fg },
        true,
    );
    app.hits.reg(bx, by, bw, bh, Click::FocusQuery);
    let qy = by + 3;
    c.text(bx + 4, qy, "⌕", p.accent, Some(panel), true);
    let qx = bx + 7;
    let q = app.query().to_string();
    if q.is_empty() {
        let hint = if foc {
            format!("try  {DEFAULT_QUERY}   or pick a suggestion below")
        } else {
            "press / to type   or pick a suggestion below".to_string()
        };
        c.text(qx + 1, qy, &hint, p.faint, Some(panel), false);
    }
    let err = matches!(app.outcome(), Outcome::Error(_));
    let end = text::query(c, qx, qy, &q, app.mode(), err, bw - 30, panel);
    if foc && app.tick % 8 < 5 {
        c.put(end, qy, ' ', panel, Some(p.accent), false);
    }
    super::chrome::default_range(c, app, end + 2, qy, qx + bw - 30, panel);
    if q.is_empty() {
        c.rtext(bx + bw - 5, qy, "enter ↵", p.faint, Some(panel), false);
    } else {
        let (lbl, col) = match app.outcome() {
            Outcome::Error(_) => ("invalid regex".to_string(), p.bad),
            Outcome::Hits(r) if r.partial => (format!("≥{}", plural(r.hit_count, "hit")), p.accent),
            Outcome::Hits(r) => (plural(r.hit_count, "hit"), p.accent),
            Outcome::Empty => (plural(0, "hit"), p.accent),
        };
        let ex = c.rtext(bx + bw - 5, qy, "↵", p.dim, Some(panel), false);
        c.rtext(ex - 2, qy, &lbl, col, Some(panel), true);
    }

    // modes on the bottom border
    let yb = by + bh - 1;
    let mut mx = bx + 3;
    c.put(mx, yb, '┤', bc, None, false);
    mx += 1;
    for (i, mode) in MODES.iter().enumerate() {
        let name = mode.name();
        let on = *mode == app.mode();
        let (fg, click) = mode_chip(app, *mode);
        let bg = if on { p.sel } else { panel };
        mx += c.text(mx, yb, &format!(" {name} "), fg, Some(bg), on);
        app.hits
            .reg(mx - width(name) - 2, yb, width(name) + 2, 1, click);
        if i < 3 {
            mx += c.text(mx, yb, "·", p.faint, Some(panel), false);
        }
    }
    c.put(mx, yb, '├', bc, None, false);
    let (sem, col) = match app.semantic() {
        None => (
            "semantic off · aigrep index --semantic".to_string(),
            p.faint,
        ),
        Some(s) if s.is_catching_up() => {
            (format!("semantic · {}% covered", coverage_pct(s)), p.warn)
        }
        Some(s) => (format!("semantic · {}", s.model), p.faint),
    };
    if bw >= 100 {
        let sx = bx + bw - 6 - width(&sem);
        c.put(sx, yb, '┤', bc, None, false);
        c.text(sx + 1, yb, &format!(" {sem} "), col, Some(panel), false);
        c.put(bx + bw - 3, yb, '├', bc, None, false);
    }

    // facet cheat line
    let fy = by + bh + 1;
    if let Some((key, values)) = foc.then(|| text::facet_hint(&q)).flatten() {
        let values = clip(values, bw - width(key) - 2);
        let mut fx = cx - (width(key) + 2 + width(&values)) / 2;
        fx += c.text(fx, fy, key, p.accent, None, true) + 2;
        c.text(fx, fy, &values, p.dim, None, false);
    } else {
        let mut facts = vec![
            ("harness:", "cla,cdx"),
            ("role:", "user"),
            ("after:", "30d"),
            ("project:", "billing"),
            ("-harness:", "cur"),
            ("removed:", "no"),
        ];
        let line_w = |facts: &[(&str, &str)]| {
            let each = facts.iter().map(|(k, v)| width(k) + width(v) + 3);
            8 + each.sum::<i32>()
        };
        // Narrow terminals show the first ones only.
        while line_w(&facts) - 3 > bw {
            facts.pop();
        }
        let mut fx = cx - line_w(&facts) / 2;
        fx += c.text(fx, fy, "facets", p.dim, None, false) + 2;
        for (k, v) in facts {
            fx += c.text(fx, fy, k, p.accent, None, true);
            fx += c.text(fx, fy, v, p.fg, None, false) + 3;
        }
    }

    // suggestions: try · saved · recent
    let browse_y = rows - 7;
    let gap = 4;
    let cw = 33.min((bw - 2 * gap) / 3);
    let sy = fy + 2;
    let sugs = app.suggestions();
    let columns = [
        (SuggestionColumn::Try, "▍ try", ""),
        (SuggestionColumn::Saved, "▍ saved", "ctrl-s saves a search"),
        (
            SuggestionColumn::Recent,
            "▍ recent",
            "your searches show up here",
        ),
    ];
    let columns = &columns[..if app.shows_recent() { 3 } else { 2 }];
    for (gi, &(col, title, empty)) in columns.iter().enumerate() {
        let x = bx + gi as i32 * (cw + gap);
        c.text(x + 1, sy, title, p.accent, None, true);
        let mut yy = sy + 2;
        let mut any = false;
        for (i, s) in sugs.iter().enumerate().filter(|(_, s)| s.column == col) {
            any = true;
            if yy >= browse_y - 1 {
                break;
            }
            let on = app.sug == Some(i);
            let bg = on.then_some(p.sel);
            if on {
                c.fill(x, yy, cw, 1, p.sel);
                c.put(x, yy, '▌', p.accent, Some(p.sel), false);
            }
            let (icon, icol) = match col {
                SuggestionColumn::Saved => ('★', p.warn),
                SuggestionColumn::Recent => ('◷', p.dim),
                SuggestionColumn::Try => ('›', p.faint),
            };
            c.put(x + 2, yy, icon, icol, bg, false);
            let tail = match (&s.when, s.mode) {
                (Some(w), _) => w.clone(),
                (None, MatchMode::Literal) => String::new(),
                (None, m) => m.name().to_string(),
            };
            let tw = if tail.is_empty() { 0 } else { width(&tail) + 1 };
            text::suggestion(c, x + 4, yy, &s.query, s.mode, cw - 6 - tw, bg, on);
            if !tail.is_empty() {
                let tcol = if s.mode == MatchMode::Regex {
                    p.info
                } else {
                    p.faint
                };
                c.rtext(x + cw - 2, yy, &tail, tcol, bg, false);
            }
            app.hits.reg(x, yy, cw, 1, Click::Suggestion(i));
            yy += 1;
        }
        if !any {
            c.text(x + 2, yy, empty, p.faint, None, false);
        }
    }

    // browse without a query
    let items = [
        ('1', "results"),
        ('2', "split"),
        ('3', "tree"),
        ('4', "timeline"),
        ('S', "sources"),
    ];
    let lead = "or browse everything   ";
    let tw = width(lead) + items.iter().map(|(_, l)| 1 + width(l) + 6).sum::<i32>();
    let mut x = cx - tw / 2;
    x += c.text(x, browse_y, lead, p.faint, None, false);
    for (k, l) in items {
        let x0 = x;
        x += c.text(x, browse_y, &k.to_string(), p.accent, None, true) + 1;
        x += c.text(x, browse_y, l, p.dim, None, false) + 5;
        app.hits
            .reg(x0, browse_y, 2 + width(l), 1, Click::Browse(k));
    }
}
