//! Layout 1, Results (`drawResults`): the grouped hit list with relevance meters, the context
//! strip around the selected hit, and the lower band (By harness · Index · Same thing,
//! headless).

use std::collections::HashMap;
use std::ops::Range;

use aigrep_core::config::Removed;
use aigrep_core::format::{ago, bytes};
use aigrep_core::{adapters, Grouping, HarnessId, Role, Sort};
use chrono::{DateTime, Local, NaiveDate, Utc};

use super::canvas::{clip, width, Canvas, Rect32};
use super::text;
use crate::app::{App, Click, Outcome, Row};
use crate::theme::family_name;
use crate::ui::text::{coverage_pct, plural, thousands, REMOVED_GLYPH, REMOVED_MARK};

fn local(t: DateTime<Utc>) -> DateTime<Local> {
    t.with_timezone(&Local)
}

pub(crate) fn hhmm(t: Option<DateTime<Utc>>) -> String {
    t.map_or_else(|| "—".into(), |t| local(t).format("%H:%M").to_string())
}

pub fn draw(c: &mut Canvas, app: &mut App, r: Rect32) {
    let p = c.p;
    // The lower band needs 8 rows; on short terminals the list takes the whole area.
    let band = r.h >= 22;
    let mh = if band { r.h - 8 } else { r.h };
    let (bx, by, bw) = (r.x, r.y, r.w);
    let sort_l = match app.sort {
        Sort::Relevance => "relevance ↓",
        Sort::Newest => "newest first",
        Sort::Oldest => "oldest first",
    };
    let gl = match app.grouping {
        Grouping::None => "ungrouped".to_string(),
        g => format!("grouped by {}", g.name()),
    };
    c.boxed(
        Rect32::new(bx, by, bw, mh),
        Some(&format!("Results · {gl} · {sort_l}")),
        p.accent,
        p.accent,
        true,
    );
    c.inset(bx + bw - 22, by, "g group · o sort", p.faint, false);
    let ix = bx + 3;
    let re = bx + bw - 4;
    let meter_w = 8;
    let meter_x = re - meter_w + 1;
    let time_x = meter_x - 7;

    // column header
    let hy = by + 1;
    c.fill(bx + 1, hy, bw - 2, 1, p.panel_alt);
    let head = match app.grouping {
        Grouping::Harness => "harness  ›  session  ›  hit",
        Grouping::Project => "project  ›  session  ›  hit",
        Grouping::Day => "day  ›  session  ›  hit",
        Grouping::None => "session  ›  hit",
    };
    let pa = Some(p.panel_alt);
    c.text(ix, hy, head, p.dim, pa, false);
    let by_time = app.sort != Sort::Relevance;
    c.text(
        time_x,
        hy,
        "time",
        if by_time { p.accent } else { p.dim },
        pa,
        by_time,
    );
    c.text(
        meter_x - 1,
        hy,
        "relevance",
        if by_time { p.dim } else { p.accent },
        pa,
        !by_time,
    );

    // The context strip needs 9 rows (hairline, header, 7 messages).
    let strip = mh >= 18;
    let list_top = by + 2;
    let list_h = if strip { mh - 12 } else { mh - 3 }.max(1) as usize;
    let rows = app.rows();
    let sel = app.selected();
    if let Some(s) = sel {
        if s < app.scroll {
            app.scroll = s;
        }
        if s >= app.scroll + list_h {
            app.scroll = s + 1 - list_h;
        }
    }
    app.scroll = app.scroll.min(rows.len().saturating_sub(list_h));

    match app.outcome() {
        Outcome::Empty => {
            let msg = format!(
                "type a query — every session from {} harnesses is searchable, {} indexed",
                HarnessId::ALL.len(),
                plural(app.stats.sessions, "session")
            );
            c.text(
                ix + 2,
                list_top + 1,
                &clip(&msg, bw - 8),
                p.dim,
                None,
                false,
            );
        }
        Outcome::Error(e) => {
            let e = e.clone();
            c.text(ix + 2, list_top + 1, &format!("✗ {e}"), p.bad, None, true);
            let hint = "fix the pattern or press tab for fuzzy mode";
            c.text(ix + 2, list_top + 2, hint, p.dim, None, false);
        }
        Outcome::Hits(_) if rows.is_empty() => {
            let msg = "no hits · try fewer facets or fuzzy mode (tab)";
            c.text(ix + 2, list_top + 1, msg, p.dim, None, false);
        }
        Outcome::Hits(_) => {}
    }

    let groups = app.outcome().groups().to_vec();
    for k in 0..list_h {
        let i = k + app.scroll;
        let Some(&row) = rows.get(i) else { break };
        let y = list_top + k as i32;
        let on = sel == Some(i);
        let bg = on.then_some(p.sel);
        if on {
            c.fill(bx + 1, y, bw - 2, 1, p.sel);
            c.put(bx + 1, y, '▌', p.accent, Some(p.sel), false);
        }
        let fg = if on { p.sel_fg } else { p.fg };
        match row {
            Row::Group { g, folded } => {
                let g = &groups[g];
                c.put(ix, y, if folded { '▸' } else { '▾' }, p.faint, bg, false);
                match (app.grouping, g.harness) {
                    (Grouping::Harness, Some(h)) => {
                        c.chip(ix + 2, y, h);
                        if let Some(info) = adapters::registry()
                            .iter()
                            .map(|a| a.info())
                            .find(|i| i.id == h)
                        {
                            let nm = info.name;
                            c.text(ix + 8, y, nm, fg, bg, true);
                            let (dot, dcol) = p.support_dot(info.support);
                            c.text(ix + 9 + width(nm), y, dot, dcol, bg, false);
                            c.text(
                                ix + 11 + width(nm),
                                y,
                                family_name(info.family),
                                p.faint,
                                bg,
                                false,
                            );
                        }
                    }
                    (Grouping::Project, _) => {
                        let path = std::path::Path::new(&g.label);
                        let orphan = path.is_absolute() && !app.project_exists(path);
                        let shown = if path.is_absolute() {
                            app.display_path(path)
                        } else {
                            g.label.clone()
                        };
                        c.text(
                            ix + 2,
                            y,
                            &shown,
                            if orphan { p.bad } else { p.info },
                            bg,
                            true,
                        );
                        if orphan {
                            c.text(
                                ix + 3 + width(&shown),
                                y,
                                "✗ folder deleted",
                                p.bad,
                                bg,
                                false,
                            );
                        }
                    }
                    _ => {
                        let lbl = NaiveDate::parse_from_str(&g.label, "%Y-%m-%d")
                            .map(|d| d.format("%a %d %b %Y").to_string())
                            .unwrap_or_else(|_| g.label.clone());
                        c.text(ix + 2, y, &lbl, fg, bg, true);
                    }
                }
                let right = format!(
                    "{} · {}",
                    plural(g.hit_count, "hit"),
                    plural(g.sessions.len(), "session")
                );
                c.rtext(re, y, &right, p.dim, bg, false);
                if let (Grouping::Harness, Some(h)) = (app.grouping, g.harness) {
                    app.hits.reg(bx + 1, y, bw - 2, 1, Click::Row(i));
                    app.hits.reg(ix + 2, y, 5, 1, Click::ToggleHarness(h));
                    continue;
                }
            }
            Row::Session { g, s, folded } => {
                let sr = &groups[g].sessions[s];
                let ss = &sr.session;
                let off = if app.grouping == Grouping::Harness {
                    0
                } else {
                    6
                };
                c.put(
                    ix + 2,
                    y,
                    if folded { '▸' } else { '▾' },
                    p.faint,
                    bg,
                    false,
                );
                if off > 0 {
                    c.chip(ix + 4, y, ss.key.harness);
                }
                let when = local(ss.started).format("%Y-%m-%d %H:%M").to_string();
                c.text(ix + 4 + off, y, &when, p.dim, bg, false);
                let orphan = ss
                    .project
                    .as_deref()
                    .is_some_and(|p| !app.project_exists(p));
                // Right side first, so the project and branch give way on narrow terminals.
                let hl = plural(sr.hit_count, "hit");
                let hx = c.rtext(re, y, &hl, p.dim, bg, false);
                let rx = match (ss.removed, orphan) {
                    (true, _) => c.rtext(hx - 3, y, REMOVED_MARK, p.warn, bg, false),
                    // Nothing before the hits: `✗ folder deleted` takes the id's place.
                    (false, true) => hx - 1,
                    (false, false) => {
                        let short: String = ss.key.id.chars().take(8).collect();
                        c.rtext(hx - 3, y, &short, p.faint, bg, false)
                    }
                };
                let rx = if orphan {
                    c.rtext(rx - 2, y, "✗ folder deleted", p.bad, bg, false)
                } else {
                    rx
                };
                let px = ix + 22 + off;
                let room = |x: i32, w: i32| w.min(rx - 2 - x);
                if app.grouping == Grouping::Project {
                    let name = ss.harness_name();
                    c.text(px, y, &clip(name, room(px, 28)), fg, bg, on);
                } else {
                    let proj = ss
                        .project
                        .as_deref()
                        .map_or_else(|| "(no project)".to_string(), |p| app.display_path(p));
                    let col = if orphan { p.bad } else { p.info };
                    c.text(px, y, &clip(&proj, room(px, 28)), col, bg, on);
                }
                let bx2 = ix + 52 + off;
                if let Some(br) = ss.branch.as_ref().filter(|_| room(bx2, 24) >= 4) {
                    let w = room(bx2, 24) - 2;
                    c.text(
                        bx2,
                        y,
                        &format!("⎇ {}", clip(br, w.min(22))),
                        p.dim,
                        bg,
                        false,
                    );
                }
            }
            Row::Hit { g, s, h } => {
                let sr = &groups[g].sessions[s];
                let hit = &sr.hits[h];
                let gy = hit.role.glyph();
                c.text(ix + 6, y, gy, p.role(hit.role), bg, hit.role == Role::User);
                let (line, ranges) = text::one_line(&hit.text, &hit.hit.ranges);
                let (line, ranges) = shell_prefix(hit.role, line, ranges);
                let sx = ix + 9;
                text::rich(c, sx, y, &line, &ranges, time_x - 2 - sx, fg, bg);
                c.text(time_x, y, &hhmm(hit.ts), p.dim, bg, false);
                c.meter(meter_x, y, sr.relevance, meter_w, bg);
            }
            Row::More { n, .. } => {
                let mut mx = ix + 6;
                mx += c.text(
                    mx,
                    y,
                    &format!("… {}", plural(n, "more session")),
                    p.faint,
                    bg,
                    false,
                ) + 3;
                mx += c.text(mx, y, "l", p.accent, bg, true) + 1;
                let more = format!("load {} more", app.per_group());
                c.text(mx, y, &more, p.faint, bg, false);
            }
        }
        app.hits.reg(bx + 1, y, bw - 2, 1, Click::Row(i));
    }
    if rows.len() > list_h {
        let th = ((list_h * list_h) as f32 / rows.len() as f32)
            .round()
            .max(1.0) as usize;
        let max_scroll = (rows.len() - list_h).max(1);
        let ty = ((list_h - th) as f32 * app.scroll as f32 / max_scroll as f32).round() as usize;
        for j in 0..list_h {
            let col = if j >= ty && j < ty + th {
                p.accent
            } else {
                p.border
            };
            c.put(bx + bw - 1, list_top + j as i32, '│', col, None, false);
        }
    }

    if strip {
        let sy = list_top + list_h as i32;
        c.hline(bx + 1, sy, bw - 2, p.border);
        if let (Some(pos), Outcome::Hits(_)) = (app.current(), app.outcome()) {
            let (g, s, h) = (pos.group, pos.session, pos.hit);
            context(
                c,
                app,
                &groups,
                (g, s, h),
                Rect32::new(bx, sy + 1, bw, 8),
                ix,
                re,
            );
        }
    }

    if band {
        lower_band(c, app, Rect32::new(bx, by + mh, bw, r.h - mh));
    }
}

/// Shell hits read `$ cmd`.
pub(crate) fn shell_prefix(
    role: Role,
    line: String,
    ranges: Vec<Range<usize>>,
) -> (String, Vec<Range<usize>>) {
    if role != Role::Shell {
        return (line, ranges);
    }
    let moved = ranges.into_iter().map(|r| r.start + 2..r.end + 2).collect();
    (format!("$ {line}"), moved)
}

/// `▍ context ±3 · chip · project · id · msg i/n`, then 7 messages around the hit.
#[allow(clippy::too_many_arguments)]
fn context(
    c: &mut Canvas,
    app: &mut App,
    groups: &[aigrep_core::SessionGroup],
    (g, s, h): (usize, usize, usize),
    r: Rect32,
    ix: i32,
    re: i32,
) {
    let p = c.p;
    let sr = &groups[g].sessions[s];
    let ss = &sr.session;
    let Some(hit) = sr.hits.get(h) else { return };
    let hit_idx = hit.hit.msg_idx;
    let ranges: HashMap<u32, Vec<Range<usize>>> = sr
        .hits
        .iter()
        .map(|x| (x.hit.msg_idx, x.hit.ranges.clone()))
        .collect();
    let messages = app.context_messages(&ss.key).to_vec();
    let dy = r.y;
    let mut x = ix;
    c.put(x, dy, '▍', p.accent, None, false);
    x += 2;
    x += c.text(x, dy, "context ±3", p.fg, None, true) + 1;
    x += c.text(x, dy, "·", p.faint, None, false) + 1;
    x += c.chip(x, dy, ss.key.harness) + 1;
    let orphan = ss
        .project
        .as_deref()
        .is_some_and(|p| !app.project_exists(p));
    let proj = ss
        .project
        .as_deref()
        .map_or_else(|| "(no project)".to_string(), |p| app.display_path(p));
    x += c.text(
        x,
        dy,
        &proj,
        if orphan { p.bad } else { p.info },
        None,
        false,
    ) + 1;
    let pos = messages.iter().position(|m| m.idx == hit_idx).unwrap_or(0);
    let short: String = ss.key.id.chars().take(8).collect();
    let tail = format!("· {short} · msg {}/{}", pos + 1, messages.len());
    x += c.text(x, dy, &tail, p.dim, None, false);
    let ky = c.rtext(re, dy, "open transcript", p.dim, None, false);
    if ss.removed && x + 1 + width(REMOVED_MARK) < ky - 2 {
        c.text(x + 1, dy, REMOVED_MARK, p.warn, None, false);
    }
    c.rtext(ky - 2, dy, "v", p.accent, None, true);
    app.hits.reg(
        ky - 2,
        dy,
        17,
        1,
        Click::Press(ratatui::crossterm::event::KeyCode::Char('v')),
    );

    let n = messages.len();
    let a = pos.saturating_sub(3).min(n.saturating_sub(7));
    for (j, m) in messages.iter().skip(a).take(7).enumerate() {
        let yy = dy + 1 + j as i32;
        let is_sel = m.idx == hit_idx;
        let bg = is_sel.then_some(p.sel);
        if is_sel {
            c.fill(r.x + 1, yy, r.w - 2, 1, p.sel);
            c.put(r.x + 1, yy, '▌', p.accent, Some(p.sel), false);
        }
        c.text(ix + 2, yy, &hhmm(m.ts), p.faint, bg, false);
        c.text(
            ix + 8,
            yy,
            m.role.glyph(),
            p.role(m.role),
            bg,
            m.role == Role::User,
        );
        let rs = ranges.get(&m.idx).cloned().unwrap_or_default();
        let (line, rs) = text::one_line(&m.text, &rs);
        let (line, rs) = match m.role {
            Role::Tool => (format!("{line}  ▸"), rs),
            role => shell_prefix(role, line, rs),
        };
        let fg = if m.role == Role::Tool {
            p.faint
        } else if is_sel {
            p.sel_fg
        } else {
            p.fg
        };
        text::rich(c, ix + 11, yy, &line, &rs, re - ix - 11, fg, bg);
    }
}

fn lower_band(c: &mut Canvas, app: &mut App, r: Rect32) {
    let p = c.p;
    let (bx, y0, bw, bh) = (r.x, r.y, r.w, r.h);
    let (w1, w2) = (30, 36);
    let w3 = bw - w1 - w2 - 4;

    c.boxed(
        Rect32::new(bx, y0, w1, bh),
        Some("By harness"),
        p.border,
        p.fg,
        false,
    );
    let mut per: HashMap<HarnessId, usize> = HashMap::new();
    for g in app.outcome().groups() {
        for s in &g.sessions {
            *per.entry(s.session.key.harness).or_default() += s.hit_count;
        }
    }
    let mut top: Vec<(HarnessId, usize)> = per.into_iter().collect();
    top.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let max = top.first().map_or(1, |t| t.1.max(1));
    for (i, (h, n)) in top.iter().take(5).enumerate() {
        let yy = y0 + 2 + i as i32;
        c.chip(bx + 3, yy, *h);
        app.hits.reg(bx + 3, yy, 5, 1, Click::ToggleHarness(*h));
        let col = p.chip(*h).0;
        c.bar(bx + 9, yy, *n as f32 / max as f32, w1 - 19, col, None);
        c.rtext(bx + w1 - 3, yy, &thousands(*n), p.dim, None, false);
    }
    if top.len() > 5 {
        let more = format!("+{} more harnesses", top.len() - 5);
        c.inset(bx + 2, y0 + bh - 1, &more, p.faint, false);
    }

    let x2 = bx + w1 + 2;
    c.boxed(
        Rect32::new(x2, y0, w2, bh),
        Some("Index"),
        p.border,
        p.fg,
        false,
    );
    let st = &app.stats;
    let stores = if st.stores == 1 { "store" } else { "stores" };
    let spin = crate::theme::SPINNER[(app.tick % 10) as usize];
    let watching = match &app.live().watching {
        aigrep_core::Watching::Live { roots } => (
            format!(
                "{spin} {roots} {} live",
                if *roots == 1 { "store" } else { "stores" }
            ),
            p.good,
        ),
        aigrep_core::Watching::Polling { every, .. } => {
            (format!("polling every {}s", every.as_secs()), p.warn)
        }
        aigrep_core::Watching::Off => ("off · rescan on start".to_string(), p.faint),
    };
    let rows = [
        (
            "sessions",
            format!("{} in {} {stores}", thousands(st.sessions), st.stores),
            p.fg,
        ),
        (
            "removed",
            match (st.removed, app.config().index.removed) {
                (0, Removed::Keep) => "none".to_string(),
                (0, Removed::Delete) => "dropped on rescan".to_string(),
                (n, _) => format!("{REMOVED_GLYPH} {} kept", thousands(n)),
            },
            p.fg,
        ),
        (
            "on disk",
            format!(
                "{} · index {}",
                bytes(st.store_bytes),
                bytes(st.index_bytes)
            ),
            p.fg,
        ),
        (
            "updated",
            // `now`, not `just now`: the value gets 21 columns.
            match ago(app.now(), app.indexed_at).as_str() {
                "just now" => "now · incremental".to_string(),
                ago => format!("{ago} · incremental"),
            },
            p.fg,
        ),
        ("watching", watching.0, watching.1),
        match app.semantic() {
            None => ("semantic", "off".to_string(), p.faint),
            Some(s) if s.is_catching_up() => (
                "semantic",
                format!("{spin} {} · {}%", s.model, coverage_pct(s)),
                p.warn,
            ),
            Some(s) => (
                "semantic",
                format!("{} · {}", s.model, bytes(s.bytes)),
                p.fg,
            ),
        },
    ];
    for (i, (k, v, col)) in rows.iter().enumerate() {
        let yy = y0 + 1 + i as i32;
        c.text(x2 + 3, yy, k, p.dim, None, false);
        c.text(x2 + 13, yy, &clip(v, w2 - 15), *col, None, false);
    }

    if w3 < 30 {
        return;
    }
    let x3 = x2 + w2 + 2;
    c.boxed(
        Rect32::new(x3, y0, w3, bh),
        Some("Same thing, headless"),
        p.border,
        p.fg,
        false,
    );
    let cmds = [
        (
            "npx @aigrep/cli \"retry\" --harness cla --json",
            "same hits as JSON",
        ),
        (
            "npx @aigrep/cli --file src/auth.rs",
            "every session that touched it",
        ),
        ("npx @aigrep/mcp", "serve the index to agents"),
    ];
    // Each command on one line, what it does on the next, from the first inner row so the three
    // pairs fill the block's 6 inner rows.
    for (i, (cmd, why)) in cmds.iter().enumerate() {
        let yy = y0 + 1 + i as i32 * 2;
        c.text(x3 + 3, yy, "$ ", p.good, None, false);
        c.text(x3 + 5, yy, &clip(cmd, w3 - 8), p.fg, None, true);
        c.text(x3 + 5, yy + 1, &clip(why, w3 - 8), p.dim, None, false);
    }
}
