//! Layout 4, Timeline (`drawTimeline`): one row per day against a 0–24 h axis, sessions as
//! `█` blocks in their chip colour, the family legend on the bottom border, and the selected
//! session's hits below.

use aigrep_core::{adapters, AdapterInfo, Family, HarnessId, Role};
use chrono::{Datelike, Weekday};

use super::canvas::{clip, width, Canvas, Rect32};
use super::results::{hhmm, shell_prefix};
use super::text;
use crate::app::{App, Click};
use crate::ui::text::{plural, REMOVED_MARK};

/// The top block's height at 132×40; shorter terminals give it less.
const TOP: i32 = 16;

/// The legend's families, in the prototype's order.
const FAMILIES: [Family; 8] = [
    Family::Anthropic,
    Family::OpenAi,
    Family::Google,
    Family::GitHub,
    Family::XAi,
    Family::Mistral,
    Family::Editors,
    Family::Oss,
];

fn info(h: HarnessId) -> Option<&'static AdapterInfo> {
    adapters::registry()
        .iter()
        .map(|a| a.info())
        .find(|i| i.id == h)
}

/// A block's colour: the chip's bright side (its text colour in truecolor, its fill in ANSI,
/// where every chip's text is black).
fn block_colour(p: &crate::theme::Palette, h: HarnessId) -> ratatui::style::Color {
    let (fg, bg) = p.chip(h);
    if p.truecolor {
        fg
    } else {
        bg
    }
}

/// `Thu 10 Dec`, or `older`.
fn day_label(d: Option<chrono::NaiveDate>) -> String {
    d.map_or_else(|| "older".into(), |d| d.format("%a %d %b").to_string())
}

pub fn draw(c: &mut Canvas, app: &mut App, r: Rect32) {
    let p = c.p;
    let days = app.timeline_days();
    let groups = app.outcome().groups().to_vec();
    let bh = TOP.min(r.h - 7).max(5);
    let total: usize = days.iter().map(|d| d.sessions.len()).sum();
    c.boxed(
        Rect32::new(r.x, r.y, r.w, bh),
        Some(&format!(
            "Timeline · {} by day, all harnesses",
            plural(total, "session")
        )),
        p.accent,
        p.accent,
        true,
    );
    let pa = Some(p.panel_alt);
    let hy = r.y + 1;
    c.fill(r.x + 1, hy, r.w - 2, 1, p.panel_alt);
    let gx0 = r.x + 16;
    let gw = r.w - 16 - 26;
    let re = r.x + r.w - 3;
    c.text(r.x + 3, hy, "day", p.dim, pa, false);
    for hh in (0..=24).step_by(3) {
        let x = gx0 + (hh * gw + 12) / 24;
        c.text(x, hy, &format!("{:02}", hh % 24), p.dim, pa, false);
    }
    c.rtext(re, hy, "sessions · hits", p.dim, pa, false);

    let vis = (bh - 3).max(1) as usize;
    let tl = &mut app.timeline;
    let day = tl.day.min(days.len().saturating_sub(1));
    if day < tl.scroll {
        tl.scroll = day;
    }
    if day >= tl.scroll + vis {
        tl.scroll = day + 1 - vis;
    }
    let (scroll, blk_sel) = (tl.scroll, tl.blk);
    for k in 0..vis {
        let i = k + scroll;
        let Some(dd) = days.get(i) else { break };
        let y = r.y + 2 + k as i32;
        let on = i == day;
        let bg = on.then_some(p.sel);
        if on {
            c.fill(r.x + 1, y, r.w - 2, 1, p.sel);
            c.put(r.x + 1, y, '▌', p.accent, bg, false);
        }
        let weekend = dd
            .date
            .is_some_and(|d| matches!(d.weekday(), Weekday::Sat | Weekday::Sun));
        let fg = if on {
            p.sel_fg
        } else if weekend {
            p.faint
        } else {
            p.fg
        };
        c.text(r.x + 3, y, &day_label(dd.date), fg, bg, on);
        for hh in (0..24).step_by(3) {
            c.put(gx0 + (hh * gw + 12) / 24, y, '·', p.border, bg, false);
        }
        let blk = blk_sel.min(dd.sessions.len().saturating_sub(1));
        let mut label = None;
        let mut hits = 0;
        for (bi, &(g, s)) in dd.sessions.iter().enumerate() {
            let sr = &groups[g].sessions[s];
            let ss = &sr.session;
            hits += sr.hit_count;
            let minutes = (ss.updated - ss.started).num_minutes();
            let (bx, bl) = crate::app::timeline::block(ss.started, minutes, gx0, gw);
            let is_sel = on && bi == blk;
            let col = if is_sel {
                p.accent
            } else {
                block_colour(&p, ss.key.harness)
            };
            c.text(bx, y, &"█".repeat(bl as usize), col, bg, false);
            if is_sel {
                label = Some((bx, bl, g, s));
            }
            app.hits.reg(bx, y, bl, 1, Click::TimelineBlock(i, bi));
        }
        let cnt = if dd.sessions.is_empty() {
            "—".to_string()
        } else {
            format!("{} · {hits}", dd.sessions.len())
        };
        let cnt_fg = if dd.sessions.is_empty() {
            p.faint
        } else {
            p.dim
        };
        c.rtext(re, y, &cnt, cnt_fg, bg, false);
        if let Some((bx, bl, g, s)) = label {
            let ss = &groups[g].sessions[s].session;
            let proj = ss
                .project
                .as_deref()
                .map_or_else(|| "(no project)".to_string(), |p| app.display_path(p));
            let l = format!("{} {proj}", hhmm(Some(ss.started)));
            // Right of the block when it fits, else left of it, else right of it clipped (the
            // prototype moves it left onto the block, hiding the selection on narrow grids).
            let lw = 6 + width(&l);
            let end = gx0 + gw + 2;
            let mut lx = if bx + bl + 1 + lw > end && bx - 1 - lw >= gx0 {
                bx - 1 - lw
            } else {
                bx + bl + 1
            };
            if end - lx >= 6 {
                lx += c.chip(lx, y, ss.key.harness) + 1;
                c.text(lx, y, &clip(&l, end - lx), p.sel_fg, bg, true);
            }
        }
        app.hits.reg(r.x + 1, y, 14, 1, Click::TimelineBlock(i, 0));
    }

    // The family legend on the bottom border.
    let mut lx = r.x + 3;
    let ly = r.y + bh - 1;
    for f in FAMILIES {
        let Some(h) = HarnessId::ALL
            .into_iter()
            .find(|h| info(*h).is_some_and(|i| i.family == f))
        else {
            continue;
        };
        let name = crate::theme::family_name(f);
        let s = format!(" {} ", name.split(' ').next().unwrap_or(name));
        if lx + width(&s) + 1 > r.x + r.w - 2 {
            break;
        }
        c.put(lx, ly, '█', block_colour(&p, h), None, false);
        c.text(lx + 1, ly, &s, p.dim, None, false);
        lx += width(&s) + 2;
    }

    selected(c, app, &groups, Rect32::new(r.x, r.y + bh, r.w, r.h - bh));
}

/// The selected session: header, hits, actions.
fn selected(c: &mut Canvas, app: &mut App, groups: &[aigrep_core::SessionGroup], r: Rect32) {
    let p = c.p;
    let Some((g, s)) = app.timeline.current(&app.timeline_days()) else {
        c.boxed(r, Some("No sessions this day"), p.border, p.dim, false);
        c.text(
            r.x + 3,
            r.y + 2,
            "pick another day with ↑↓",
            p.dim,
            None,
            false,
        );
        return;
    };
    let sr = &groups[g].sessions[s];
    let ss = &sr.session;
    let title = format!(
        "Session · {} {}",
        day_label(Some(crate::app::timeline::local(ss.started).date_naive())),
        hhmm(Some(ss.started))
    );
    c.boxed(r, Some(&title), p.border, p.fg, false);
    let y = r.y + 1;
    let re = r.x + r.w - 3;
    let hl = plural(sr.hit_count, "hit");
    let rx = c.rtext(re, y, &hl, p.accent, None, true);
    // The mark keeps its place when the fields before it are cut.
    let mark_w = if ss.removed {
        width(REMOVED_MARK) + 2
    } else {
        0
    };
    let room = |x: i32| rx - 2 - mark_w - x;
    let mut x = r.x + 3;
    x += c.chip(x, y, ss.key.harness) + 1;
    let name = ss.harness_name();
    x += c.text(x, y, &clip(name, room(x)), p.fg, None, true) + 2;
    let orphan = ss
        .project
        .as_deref()
        .is_some_and(|p| !app.project_exists(p));
    let proj = ss
        .project
        .as_deref()
        .map_or_else(|| "(no project)".to_string(), |p| app.display_path(p));
    let col = if orphan { p.bad } else { p.info };
    x += c.text(x, y, &clip(&proj, room(x).max(0)), col, None, false) + 2;
    if let Some(br) = &ss.branch {
        if room(x) > 4 {
            x += c.text(x, y, &clip(&format!("⎇ {br}"), room(x)), p.dim, None, false) + 2;
        }
    }
    let model = ss.models.first().map_or("model unknown", |m| m.as_str());
    let short: String = ss.key.id.chars().take(8).collect();
    let mins = (ss.updated - ss.started).num_minutes().max(0);
    let tail = format!("· {mins}m · {model} · {short}");
    if room(x) > 0 {
        x += c.text(x, y, &clip(&tail, room(x)), p.faint, None, false) + 2;
    }
    if ss.removed {
        c.text(x.min(rx - mark_w), y, REMOVED_MARK, p.warn, None, false);
    }
    c.hline(r.x + 1, y + 1, r.w - 2, p.border);

    let meter_x = re - 7;
    let time_x = meter_x - 7;
    let n = (r.h - 6).max(1) as usize;
    for (j, hit) in sr.hits.iter().take(n).enumerate() {
        let yy = y + 2 + j as i32;
        if yy >= r.y + r.h - 1 {
            break;
        }
        c.text(
            r.x + 4,
            yy,
            hit.role.glyph(),
            p.role(hit.role),
            None,
            hit.role == Role::User,
        );
        let (line, ranges) = text::one_line(&hit.text, &hit.hit.ranges);
        let (line, ranges) = shell_prefix(hit.role, line, ranges);
        let sx = r.x + 7;
        text::rich(c, sx, yy, &line, &ranges, time_x - 2 - sx, p.fg, None);
        c.text(time_x, yy, &hhmm(hit.ts), p.dim, None, false);
        c.meter(meter_x, yy, sr.relevance, 8, None);
    }
    if r.h >= 7 {
        let acts = "[enter] cd   [r] resume   [v] read   [e] editor   [o] pane   [y] copy path";
        c.text(
            r.x + 3,
            r.y + r.h - 2,
            &clip(acts, r.w - 6),
            p.faint,
            None,
            false,
        );
    }
}
