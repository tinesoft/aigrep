//! Layout 2, Split (`drawSplit`): the facet sidebar (30 wide), the hit list (50) and a live
//! transcript of the selected hit (the rest). The focused pane gets the accent border.

use chrono::Local;

use super::canvas::{clip, width, Canvas, Rect32};
use super::reader::{glyph, short, transcript};
use super::text;
use crate::app::{App, Click, FacetRow, Outcome, PickLabel, SplitFocus};
use crate::ui::text::{thousands, REMOVED_MARK};

/// The facet sidebar's width.
const SW: i32 = 30;
/// The hit list's width, when there is room for it.
const MW: i32 = 50;
/// Below these widths the live transcript is dropped and the hit list takes the rest.
const MIN_MW: i32 = 36;
const MIN_PW: i32 = 30;

pub fn draw(c: &mut Canvas, app: &mut App, r: Rect32) {
    let ffoc = app.split().focus == SplitFocus::Facets;
    facets(c, app, Rect32::new(r.x, r.y, SW, r.h), ffoc);
    let mx = r.x + SW + 2;
    let rest = r.x + r.w - mx;
    if rest < MIN_MW + 2 + MIN_PW {
        hits(c, app, Rect32::new(mx, r.y, rest, r.h), !ffoc);
        return;
    }
    let mw = (rest - 2 - MIN_PW).min(MW);
    hits(c, app, Rect32::new(mx, r.y, mw, r.h), !ffoc);
    let px = mx + mw + 2;
    live(c, app, Rect32::new(px, r.y, r.x + r.w - px, r.h));
}

fn pane(c: &mut Canvas, r: Rect32, title: &str, focused: bool) {
    let p = c.p;
    let (border, title_fg) = if focused {
        (p.accent, p.accent)
    } else {
        (p.border, p.fg)
    };
    c.boxed(r, Some(title), border, title_fg, focused);
}

fn facets(c: &mut Canvas, app: &mut App, r: Rect32, focused: bool) {
    let p = c.p;
    pane(c, r, "Facets", focused);
    let rows = app.facet_rows();
    let facet_sel = app.split().facet_sel;
    // scroll so the selected facet stays in view
    let vis = (r.h - 3).max(1) as usize;
    let sel_line = rows
        .iter()
        .enumerate()
        .filter(|(_, row)| matches!(row, FacetRow::Pick(_)))
        .nth(facet_sel)
        .map_or(0, |(i, _)| i);
    let skip = if focused {
        (sel_line + 1).saturating_sub(vis)
    } else {
        0
    };
    let mut y = r.y + 2;
    let mut si = rows[..skip.min(rows.len())]
        .iter()
        .filter(|row| matches!(row, FacetRow::Pick(_)))
        .count();
    for row in rows.into_iter().skip(skip) {
        if y > r.y + r.h - 2 {
            break;
        }
        let pick = match row {
            FacetRow::Gap => {
                y += 1;
                continue;
            }
            FacetRow::Section(l) => {
                c.text(r.x + 2, y, &format!("▍ {l}"), p.accent, None, true);
                y += 1;
                continue;
            }
            FacetRow::More(n) => {
                let s = format!("+ {n} more harness{}", if n == 1 { "" } else { "es" });
                c.text(r.x + 4, y, &s, p.faint, None, false);
                y += 1;
                continue;
            }
            FacetRow::Pick(pick) => pick,
        };
        let idx = si;
        si += 1;
        let on = focused && idx == facet_sel;
        let bg = on.then_some(p.sel);
        let fg = if on { p.sel_fg } else { p.fg };
        if on {
            c.fill(r.x + 1, y, r.w - 2, 1, p.sel);
            c.put(r.x + 1, y, '▌', p.accent, Some(p.sel), false);
        }
        let mark = match (pick.radio, pick.on) {
            (true, true) => "(•)",
            (true, false) => "( )",
            (false, true) => "[✓]",
            (false, false) => "[ ]",
        };
        let mc = if pick.on { p.accent } else { p.faint };
        c.text(r.x + 3, y, mark, mc, bg, pick.on);
        match &pick.label {
            PickLabel::Harness(h) => {
                c.chip(r.x + 7, y, *h);
                let name = h.name();
                c.text(r.x + 13, y, &clip(name, 9), fg, bg, false);
            }
            PickLabel::Role(role) => {
                glyph(c, r.x + 7, y, *role, bg);
                c.text(r.x + 10, y, role.name(), fg, bg, false);
            }
            PickLabel::Text(t) => {
                c.text(r.x + 7, y, &clip(t, r.w - 16), fg, bg, false);
            }
        }
        c.rtext(r.x + r.w - 3, y, &thousands(pick.count), p.dim, bg, false);
        app.hits.reg(r.x + 1, y, r.w - 2, 1, Click::Facet(idx));
        y += 1;
    }
}

fn hits(c: &mut Canvas, app: &mut App, r: Rect32, focused: bool) {
    let p = c.p;
    let total = app.outcome().results().map_or(0, |x| x.hit_count);
    pane(c, r, &format!("Hits · {}", thousands(total)), focused);
    let list = app.split_hits();
    if list.is_empty() {
        let (msg, col) = match app.outcome() {
            Outcome::Error(e) => (e.clone(), p.bad),
            _ => ("no hits".to_string(), p.dim),
        };
        c.text(r.x + 3, r.y + 2, &clip(&msg, r.w - 5), col, None, false);
        return;
    }
    let lh = (r.h - 3).max(0) as usize;
    let sel = app.split_index();
    let sc = sel
        .saturating_sub(lh / 2)
        .min(list.len().saturating_sub(lh));
    let groups = app.outcome.groups();
    let mut regs = vec![];
    for k in 0..lh {
        let i = k + sc;
        let Some(&(g, s, h)) = list.get(i) else { break };
        let sr = &groups[g].sessions[s];
        let y = r.y + 2 + k as i32;
        let on = i == sel;
        let bg = on.then_some(p.sel);
        if on {
            c.fill(r.x + 1, y, r.w - 2, 1, p.sel);
            c.put(r.x + 1, y, '▌', p.accent, Some(p.sel), false);
        }
        c.chip(r.x + 3, y, sr.session.key.harness);
        let fg = if on { p.sel_fg } else { p.fg };
        match sr.hits.get(h) {
            Some(hit) => {
                glyph(c, r.x + 9, y, hit.role, bg);
                let (line, ranges) = text::one_line(&hit.text, &hit.hit.ranges);
                text::rich(c, r.x + 12, y, &line, &ranges, r.w - 15, fg, bg);
            }
            // A session listed without hits: its title (or project) and when.
            None => {
                let s = &sr.session;
                let name = s.title.clone().unwrap_or_else(|| {
                    s.project
                        .as_deref()
                        .map_or_else(|| "(no project)".to_string(), |pr| app.display_path(pr))
                });
                let when = s.updated.with_timezone(&Local).format("%m-%d").to_string();
                c.rtext(r.x + r.w - 3, y, &when, p.dim, bg, false);
                c.text(r.x + 9, y, &clip(&name, r.w - 18), fg, bg, false);
            }
        }
        regs.push((y, i));
    }
    for (y, i) in regs {
        app.hits.reg(r.x + 1, y, r.w - 2, 1, Click::SplitHit(i));
    }
}

fn live(c: &mut Canvas, app: &mut App, r: Rect32) {
    let p = c.p;
    let Some(mut rd) = app.take_live() else {
        pane(c, r, "Transcript", false);
        return;
    };
    let s = rd.session.clone();
    // Both insets, or a shorter title when the pane is too narrow for them.
    let mark_x = r.x + r.w - width(REMOVED_MARK) - 6;
    let title = "Transcript · live";
    let fits = !s.removed || r.x + 2 + width(title) + 4 <= mark_x;
    pane(c, r, if fits { title } else { "Transcript" }, false);
    if s.removed {
        // At the narrowest, the shorter title and the mark need the cell before the corner.
        let mark_x = if fits { mark_x } else { mark_x + 1 };
        c.inset(mark_x, r.y, REMOVED_MARK, p.warn, false);
    }
    let mut x = r.x + 2;
    x += c.chip(x, r.y + 1, s.key.harness) + 1;
    let orphan = s
        .project
        .as_deref()
        .is_some_and(|pr| !app.project_exists(pr));
    let proj = s
        .project
        .as_deref()
        .map_or_else(|| "(no project)".to_string(), |pr| app.display_path(pr));
    let head = match &s.branch {
        Some(b) => format!("{proj}  ⎇ {b}"),
        None => proj,
    };
    let col = if orphan { p.bad } else { p.info };
    c.text(
        x,
        r.y + 1,
        &clip(&head, r.x + r.w - 3 - x),
        col,
        None,
        false,
    );
    let sub = format!(
        "{} · {} · {}m",
        short(&s.key.id),
        s.started.with_timezone(&Local).format("%Y-%m-%d %H:%M"),
        (s.updated - s.started).num_minutes().max(0)
    );
    c.text(r.x + 2, r.y + 2, &clip(&sub, r.w - 4), p.dim, None, false);
    c.hline(r.x + 1, r.y + 3, r.w - 2, p.border);
    transcript(
        c,
        &mut rd,
        Rect32::new(r.x + 1, r.y + 4, r.w - 2, r.h - 5),
        true,
    );
    app.split.live = Some(rd);
}
