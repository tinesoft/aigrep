//! Shared chrome: `drawHeader`, `drawQuery`, `drawHints`, `drawStatus` and `drawToast`.

use std::collections::HashSet;

use aigrep_core::actions::REMOVED_WHY;
use aigrep_core::{adapters, HarnessId, MatchMode, ResumeSpec, SessionSummary};
use ratatui::crossterm::event::KeyCode;
use ratatui::style::Color;

use super::canvas::{clip, width, Canvas, Rect32};
use super::text;
use crate::app::{App, Click, Modal, Outcome, Screen, SplitFocus, ToastKind};
use crate::theme::ThemeMode;
use crate::ui::text::{count, coverage_pct, plural, thousands};

/// `(◉)╲`, the inline mark.
fn inline_mark(c: &mut Canvas, x: i32, y: i32) {
    let p = c.p;
    let bg = Some(p.header_bg);
    c.put(x, y, '(', p.faint, bg, false);
    c.put(x + 1, y, '◉', p.accent, bg, true);
    c.put(x + 2, y, ')', p.faint, bg, false);
    c.put(x + 3, y, '╲', p.dim, bg, true);
}

pub fn header(c: &mut Canvas, app: &mut App) {
    let p = c.p;
    let cols = c.cols();
    let hb = Some(p.header_bg);
    c.fill(0, 0, cols, 1, p.header_bg);
    inline_mark(c, 3, 0);
    c.put(8, 0, '⌂', p.accent, hb, true);
    c.text(10, 0, "aigrep", p.accent, hb, true);
    app.hits.reg(3, 0, 13, 1, Click::GoHome);
    c.text(17, 0, "›", p.faint, hb, false);
    c.text(19, 0, NPX_LABEL, p.dim, hb, false);

    let pos = match app.screen() {
        Screen::Start => "⌕ Search".to_string(),
        Screen::Results => "1/4  Results".to_string(),
        Screen::Splash => "Indexing".to_string(),
        Screen::Split => "2/4  Split".to_string(),
        Screen::Sources => "◫ Sources".to_string(),
        Screen::Settings => "⚙ Settings".to_string(),
        Screen::Reader => "≣ Transcript".to_string(),
        Screen::Tree => "3/4  Tree".to_string(),
        Screen::Timeline => "4/4  Timeline".to_string(),
    };
    let theme = match app.theme_mode() {
        ThemeMode::Dark => "◖ dark",
        ThemeMode::Light => "◗ light",
    };
    let accent = app.config().ui.accent.name();
    let ac_w = 2 + width(accent);
    let mut x = cols - 3 - ac_w;
    c.text(x, 0, "◆", p.accent, hb, false);
    c.text(x + 2, 0, accent, p.dim, hb, false);
    app.hits.reg(x, 0, ac_w, 1, Click::CycleAccent);
    x -= 2 + width(theme);
    c.text(x, 0, theme, p.dim, hb, false);
    app.hits.reg(x, 0, width(theme), 1, Click::ToggleTheme);
    x -= 3 + width(&pos);
    c.text(x, 0, &pos, p.dim, hb, false);

    let n = app.stats.harnesses.len();
    let summary = format!(
        "indexed {} {} · {} · {:.2}s",
        n,
        if n == 1 { "harness" } else { "harnesses" },
        plural(app.stats.sessions, "session"),
        app.search_secs
    );
    c.text(36, 0, &clip(&summary, x - 38), p.faint, hb, false);
}

/// How to run aigrep with no install: the npm package (its one bin is `aigrep`).
const NPX_LABEL: &str = "npx @aigrep/cli";

pub const MODES: [MatchMode; 4] = [
    MatchMode::Literal,
    MatchMode::Regex,
    MatchMode::Fuzzy,
    MatchMode::Semantic,
];

/// A mode chip's colour and click: semantic is faint, and says how to enable it, while off.
pub fn mode_chip(app: &App, mode: MatchMode) -> (Color, Click) {
    let p = app.palette();
    if mode == MatchMode::Semantic && app.semantic().is_none() {
        (p.faint, Click::Semantic)
    } else if mode == app.mode() {
        (p.accent, Click::Mode(mode))
    } else {
        (p.dim, Click::Mode(mode))
    }
}

/// The 5-row query box under the header.
pub fn query(c: &mut Canvas, app: &mut App) {
    let p = c.p;
    let (x, y, w, h) = (3, 2, c.cols() - 6, 5);
    let foc = app.focus;
    let panel = p.panel;
    c.fill(x, y, w, h, panel);
    let (title, border, title_fg) = if foc {
        ("search · typing", p.accent, p.accent)
    } else {
        ("search", p.border, p.fg)
    };
    c.boxed(Rect32::new(x, y, w, h), Some(title), border, title_fg, true);
    app.hits.reg(x, y, w, h, Click::FocusQuery);
    let qy = y + 2;
    c.text(x + 4, qy, "⌕", p.accent, Some(panel), true);

    let err = matches!(app.outcome(), Outcome::Error(_));
    let sem_mode = app.mode() == MatchMode::Semantic;
    // Semantic: at most 200 Hits by similarity, and "partial" while coverage is below 100%.
    let hc = match app.outcome() {
        Outcome::Error(_) => "error".to_string(),
        Outcome::Hits(r) if sem_mode && r.hit_count >= aigrep_core::SEMANTIC_HITS => {
            format!("≤{}", aigrep_core::SEMANTIC_HITS)
        }
        Outcome::Hits(r) if sem_mode => thousands(r.hit_count),
        Outcome::Hits(r) => count(r.hit_count, r.partial),
        Outcome::Empty => "0".into(),
    };
    let part = if !err && app.semantic_partial() {
        " · partial"
    } else {
        ""
    };
    let hits_w = width(&hc) + 5 + width(part);
    let hx = x + w - 5 - hits_w + 1;
    c.text(
        hx,
        qy,
        &hc,
        if err { p.bad } else { p.accent },
        Some(panel),
        true,
    );
    c.text(hx + width(&hc) + 1, qy, "hits", p.dim, Some(panel), false);
    if !part.is_empty() {
        c.text(hx + width(&hc) + 5, qy, part, p.warn, Some(panel), false);
    }
    let mw: i32 = MODES.iter().map(|m| width(m.name()) + 2).sum::<i32>() + 3 * 3;
    let mut mx = hx - 3 - mw;
    for (i, mode) in MODES.iter().enumerate() {
        let name = mode.name();
        let on = *mode == app.mode();
        let (fg, click) = mode_chip(app, *mode);
        let bg = if on { p.sel } else { panel };
        c.text(mx, qy, &format!(" {name} "), fg, Some(bg), on);
        app.hits.reg(mx, qy, width(name) + 2, 1, click);
        mx += width(name) + 2;
        if i < 3 {
            c.text(mx + 1, qy, "·", p.faint, Some(panel), false);
            mx += 3;
        }
    }
    c.put(hx - 2, qy, '│', p.border, Some(panel), false);

    let qx0 = x + 7;
    let qmax = hx - 3 - mw - 2 - qx0;
    if app.query().is_empty() && !foc {
        let hint = "search every session · try  rate limit harness:cla,cdx role:user after:30d";
        c.text(qx0, qy, &clip(hint, qmax), p.faint, Some(panel), false);
    }
    let q = app.query().to_string();
    let end = text::query(c, qx0, qy, &q, app.mode(), err, qmax, panel);
    if foc && app.tick % 8 < 5 {
        c.put(end, qy, ' ', panel, Some(p.accent), false);
    }
    default_range(c, app, end + 2, qy, qx0 + qmax, panel);

    if let Outcome::Error(e) = app.outcome() {
        let e = e.clone();
        c.inset(x + 2, y + h - 1, &e, p.bad, false);
    } else if let Some((key, values)) = foc.then(|| text::facet_hint(&q)).flatten() {
        c.inset(x + 2, y + h - 1, &format!("{key}  {values}"), p.dim, false);
        c.text(x + 4, y + h - 1, key, p.accent, None, true);
    } else if foc && sem_mode {
        c.inset(
            x + 2,
            y + h - 1,
            "enter search (or pause) · tab mode · ctrl-u clear · esc leave",
            p.dim,
            false,
        );
    } else if foc {
        c.inset(
            x + 2,
            y + h - 1,
            "enter run · tab mode · ctrl-u clear · esc leave",
            p.dim,
            false,
        );
    } else {
        c.inset(
            x + 2,
            y + h - 1,
            "/ to type · facets: harness: role: after: project:",
            p.faint,
            false,
        );
    }
    let (sem, col) = match app.semantic() {
        None => (
            "semantic off · enable with aigrep index --semantic".to_string(),
            p.faint,
        ),
        Some(s) if s.is_catching_up() => (
            format!("semantic · {} · {}% covered", s.model, coverage_pct(s)),
            p.warn,
        ),
        Some(s) => (format!("semantic · {}", s.model), p.faint),
    };
    if w > 60 + width(&sem) {
        c.inset(x + w - 3 - width(&sem) - 3, y + h - 1, &sem, col, false);
    }
}

/// The default date range after the query text, faint and marked as a default
/// (`after:30d · default`), while it applies; nothing when it doesn't fit before `limit`.
pub fn default_range(c: &mut Canvas, app: &App, x: i32, y: i32, limit: i32, bg: Color) {
    if let Some(range) = app.default_range() {
        let label = format!("{range} · default");
        if x + width(&label) <= limit {
            c.text(x, y, &label, c.p.faint, Some(bg), false);
        }
    }
}

/// Why `r` is off for a session, or `None` when it can resume (the prototype's `resOf`).
pub fn resume_off(s: &SessionSummary) -> Option<String> {
    aigrep_core::actions::Resume::of(s)
        .off()
        .map(str::to_string)
}

/// The resume command for the header, `{id}` shortened to 8 characters and `…` (the
/// prototype's `fillCmd`), or `None` when resume is off.
pub fn resume_command(s: &SessionSummary, app: &App) -> Option<String> {
    if resume_off(s).is_some() {
        return None;
    }
    let info = adapters::registry()
        .iter()
        .map(|a| a.info())
        .find(|i| i.id == s.key.harness)?;
    let store = info
        .stores
        .iter()
        .find(|st| st.id == s.store)
        .or(info.stores.first())?;
    let ResumeSpec::Command { template, .. } = &store.resume else {
        return None;
    };
    let id: String = s.key.id.chars().take(8).collect();
    let project = s
        .project
        .as_deref()
        .map(|p| app.display_path(p))
        .unwrap_or_default();
    Some(
        template
            .replace("{id}", &format!("{id}…"))
            .replace("{project}", &project)
            .replace("{source_path}", &app.display_path(&s.source_path)),
    )
}

/// `(key, label, disabled reason)`; a reason of `Some("")` is disabled with no reason shown.
type Hint = (&'static str, String, Option<String>);

fn hint(k: &'static str, label: &str) -> Hint {
    (k, label.to_string(), None)
}

/// The context-sensitive hints (the prototype's `drawHints`).
fn hints_for(app: &App) -> Vec<Hint> {
    let mode = app.mode().name();
    if let Some(m) = app.modal() {
        return match m {
            Modal::Quit => vec![hint("q", "quit"), hint("esc", "stay")],
            Modal::Help => vec![hint("esc", "close")],
            Modal::Resume => vec![
                hint("enter", "resume"),
                (
                    "w",
                    "in a new pane".into(),
                    app.pane().is_none().then(|| app.pane_why()),
                ),
                hint("c", "copy command"),
                hint("esc", "cancel"),
            ],
            Modal::Orphan => {
                let home =
                    app.resume_in_home()
                        .err()
                        .map(|why| match why.strip_prefix("resume: ") {
                            Some(rest) => rest.to_string(),
                            None => why,
                        });
                vec![
                    hint("a", "copy aikill command"),
                    ("r", "resume in ~".into(), home),
                    hint("y", "copy path"),
                    hint("esc", "close"),
                ]
            }
            Modal::Hook => {
                let rc = app.display_path(app.hook_tab().1);
                vec![
                    hint("enter", &format!("append to {rc}")),
                    hint("c", "copy"),
                    hint("tab", "shell"),
                    hint("esc", "not now"),
                ]
            }
            Modal::Export => vec![
                hint("↑↓", "option"),
                hint("space", "toggle"),
                hint("enter", "export"),
                hint("esc", "cancel"),
            ],
            Modal::Reveal => vec![hint("enter", "reveal"), hint("esc", "keep hidden")],
            Modal::Cleanup { setting } => {
                let n = app.asked_to_drop(setting).iter().map(|(_, n)| n).sum();
                vec![
                    hint("enter", &format!("drop {}", plural(n, "session"))),
                    hint("esc", if n == 1 { "keep it" } else { "keep them" }),
                ]
            }
            Modal::Palette => vec![
                hint("type", "filter"),
                hint("↑↓", "navigate"),
                hint("enter", "run"),
                hint("esc", "close"),
            ],
        };
    }
    if app.screen() == Screen::Start && app.focus {
        return vec![
            hint("type", "query"),
            hint("enter", "search"),
            hint("tab", &format!("mode: {mode}")),
            hint("esc", "leave"),
        ];
    }
    if app.screen() == Screen::Start {
        return vec![
            hint("/", "type"),
            hint("enter", "search"),
            hint("↑↓", "suggestion"),
            hint("S", "sources"),
            hint("q", "quit"),
        ];
    }
    if app.screen() == Screen::Sources {
        return vec![
            hint("↑↓", "move"),
            hint("enter", "reindex"),
            hint("D", "clean up removed sessions"),
            hint("esc", "back"),
        ];
    }
    if app.screen() == Screen::Settings {
        return vec![
            hint("↑↓", "setting"),
            hint("←→", "change value"),
            hint("enter", "toggle"),
            hint("esc", "back"),
            hint("t", "theme"),
            hint("A", "accent"),
        ];
    }
    if app.focus {
        return vec![
            hint("type", "query"),
            hint("tab", &format!("mode: {mode}")),
            hint("enter", "run"),
            hint("ctrl-u", "clear"),
            hint("esc", "leave"),
        ];
    }
    if let (Screen::Reader, Some(r)) = (app.screen(), app.reader()) {
        return vec![
            hint("n/N", "next/prev hit"),
            hint("j/k", "scroll"),
            hint("c", "copy code"),
            hint("p", "copy prompt"),
            hint("x", "export"),
            (
                "R",
                if app.revealed() {
                    "hide secret"
                } else {
                    "reveal"
                }
                .to_string(),
                (r.session.removed && !app.revealed()).then(|| REMOVED_WHY.to_string()),
            ),
            ("r", "resume".to_string(), resume_off(&r.session)),
            hint("esc", "back"),
        ];
    }
    if app.screen() == Screen::Split {
        return split_hints(app);
    }
    let cur = app.current().map(|pos| &app.session_at(pos).session);
    let resume = ("r", "resume".to_string(), cur.and_then(resume_off));
    let orphan = cur
        .and_then(|s| s.project.as_deref())
        .is_some_and(|p| !app.project_exists(p));
    let mut hints = if app.screen() == Screen::Tree {
        vec![
            hint("/", "search"),
            hint("↑↓", "move"),
            hint("h/l", "collapse/expand"),
            hint("enter", "cd"),
            resume,
            hint("e", "editor"),
            (
                "w",
                "pane".into(),
                app.pane().is_none().then(|| app.pane_why()),
            ),
            hint("v", "read"),
        ]
    } else if app.screen() == Screen::Timeline {
        vec![
            hint("/", "search"),
            hint("↑↓", "day"),
            hint("←→ h/l", "session"),
            hint("enter", "cd"),
            resume,
            hint("v", "read"),
            hint("y", "copy path"),
        ]
    } else {
        vec![
            hint("/", "search"),
            hint("↑↓", "move"),
            hint("h/l", "fold"),
            hint("g", "group"),
            hint("o", "sort"),
            hint("enter", "cd"),
            resume,
            hint("e", "editor"),
            hint("v", "read"),
        ]
    };
    if orphan {
        for h in &mut hints {
            if h.0 == "enter" {
                h.2 = Some("folder deleted".into());
            }
        }
    }
    hints
}

/// Split's hints: the facet keys while the sidebar has focus, else the hit keys.
fn split_hints(app: &App) -> Vec<Hint> {
    if app.split().focus == SplitFocus::Facets {
        return vec![
            hint("↑↓", "facet"),
            hint("space", "toggle"),
            hint("f", "back to hits"),
            hint("/", "search"),
            hint("tab", &format!("mode: {}", app.mode().name())),
        ];
    }
    let cur = app.current().map(|pos| &app.session_at(pos).session);
    vec![
        hint("/", "search"),
        hint("↑↓", "hit"),
        hint("f", "facets"),
        hint("enter", "cd"),
        ("r", "resume".to_string(), cur.and_then(resume_off)),
        hint("v", "read"),
        hint("y", "copy path"),
        hint("o", "sort"),
    ]
}

fn hint_key(k: &str) -> Option<KeyCode> {
    Some(match k {
        "↑↓" | "←→" | "j/k" | "type" | "←→ h/l" | "1–4" | "ctrl-u" => return None,
        "enter" => KeyCode::Enter,
        "esc" => KeyCode::Esc,
        "space" => KeyCode::Char(' '),
        "tab" => KeyCode::Tab,
        "n/N" => KeyCode::Char('n'),
        "h/l" => KeyCode::Char('l'),
        _ => KeyCode::Char(k.chars().next()?),
    })
}

/// The footer buttons need a terminal this wide; narrower ones keep the room for hints.
const BUTTONS_MIN_COLS: i32 = 120;
/// `⚙ s settings` starts this far from the right edge, `: commands` a button further left and
/// `1–4 layout` one more.
const SETTINGS_FROM_RIGHT: i32 = 25;
const BUTTON_STEP: i32 = 13;
const COMMANDS_FROM_RIGHT: i32 = SETTINGS_FROM_RIGHT + BUTTON_STEP;
/// The hints end this far from the right edge with the buttons shown, else before `? help`.
const HINTS_END_WITH_BUTTONS: i32 = COMMANDS_FROM_RIGHT + BUTTON_STEP + 3;
const HINTS_END: i32 = 13;

/// `hints` made to fit in `room` cells on a removed session: the reason resume and reveal are off
/// goes first, then the hints before `esc`, the last one first, except `x`: an export is the way to
/// keep the session. Any other hint that doesn't fit is left out by the caller, with the ones after
/// it.
fn fitted(mut hints: Vec<Hint>, room: i32) -> Vec<Hint> {
    let cells = |hints: &[Hint]| -> i32 {
        let cells = |(k, d, off): &Hint| {
            let why = off.as_deref().filter(|w| !w.is_empty());
            width(k) + 1 + width(d) + why.map_or(0, |w| width(w) + 3)
        };
        hints.iter().map(|h| cells(h) + 5).sum::<i32>() - 5
    };
    let removed = |off: &Option<String>| off.as_deref() == Some(REMOVED_WHY);
    if !hints.iter().any(|(_, _, off)| removed(off)) {
        return hints;
    }
    for i in (0..hints.len()).rev() {
        if cells(&hints) > room && removed(&hints[i].2) {
            hints[i].2 = Some(String::new());
        }
    }
    if hints.last().is_some_and(|(k, _, _)| *k == "esc") {
        while cells(&hints) > room {
            let Some(i) = hints
                .iter()
                .rposition(|(k, _, _)| !["x", "esc"].contains(k))
            else {
                break;
            };
            hints.remove(i);
        }
    }
    hints
}

pub fn hints(c: &mut Canvas, app: &mut App) {
    let p = c.p;
    let (cols, y) = (c.cols(), c.rows() - 3);
    let mut x = 3;
    // The hints stop short of the footer buttons (`1–4 layout`, `: commands`, `⚙ s settings`),
    // which a modal hides and a terminal under 120 columns leaves out to keep its hints.
    let buttons = app.modal().is_none() && cols >= BUTTONS_MIN_COLS;
    let lim = cols
        - if buttons {
            HINTS_END_WITH_BUTTONS
        } else {
            HINTS_END
        };
    for (k, d, off) in fitted(hints_for(app), lim - x) {
        let dis = off.is_some();
        let extra = match &off {
            Some(why) if !why.is_empty() => format!(" ({why})"),
            _ => String::new(),
        };
        let sep = if x > 3 { 5 } else { 0 };
        let need = sep + width(k) + 1 + width(&d) + width(&extra);
        if x + need > lim {
            break;
        }
        if x > 3 {
            c.text(x, y, "  ·  ", p.faint, None, false);
            x += 5;
        }
        let x0 = x;
        c.text(x, y, k, if dis { p.faint } else { p.accent }, None, !dis);
        x += width(k) + 1;
        c.text(x, y, &d, if dis { p.faint } else { p.dim }, None, false);
        x += width(&d);
        if !extra.is_empty() {
            c.text(x, y, &extra, p.faint, None, false);
            x += width(&extra);
        }
        if let Some(code) = hint_key(k) {
            app.hits.reg(x0, y, x - x0, 1, Click::Press(code));
        }
    }
    if app.modal().is_none() {
        c.text(cols - 9, y, "?", p.accent, None, true);
        c.text(cols - 7, y, "help", p.dim, None, false);
        app.hits
            .reg(cols - 9, y, 6, 1, Click::Press(KeyCode::Char('?')));
    }
    if buttons {
        // settings, highlighted while open
        let sx = cols - SETTINGS_FROM_RIGHT;
        let on = app.screen() == Screen::Settings;
        let fg = if on { p.accent } else { p.dim };
        c.text(sx, y, "⚙", fg, None, false);
        c.text(sx + 2, y, "s", p.accent, None, true);
        c.text(sx + 4, y, "settings", fg, None, on);
        app.hits.reg(sx, y, 12, 1, Click::Settings);
        // the command palette, as in the prototype's footer
        let cx = cols - COMMANDS_FROM_RIGHT;
        c.text(cx, y, ":", p.accent, None, true);
        c.text(cx + 2, y, "commands", p.dim, None, false);
        app.hits.reg(cx, y, 10, 1, Click::Press(KeyCode::Char(':')));
        // layouts: a click goes to the next one
        let lx = cx - BUTTON_STEP;
        let layout = matches!(
            app.screen(),
            Screen::Results | Screen::Split | Screen::Tree | Screen::Timeline
        );
        c.text(lx, y, "1–4", p.accent, None, true);
        c.text(
            lx + 4,
            y,
            "layout",
            if layout { p.dim } else { p.faint },
            None,
            false,
        );
        app.hits.reg(lx, y, 10, 1, Click::NextLayout);
    }
}

pub fn status(c: &mut Canvas, app: &mut App) {
    let p = c.p;
    let (cols, y) = (c.cols(), c.rows() - 1);
    let panel = Some(p.panel);
    c.fill(0, y, cols, 1, p.panel);
    let total = HarnessId::ALL.len();
    let stats: Vec<(&str, String, &str, char)> = match (app.screen(), app.outcome().results()) {
        (
            Screen::Results
            | Screen::Split
            | Screen::Sources
            | Screen::Settings
            | Screen::Reader
            | Screen::Tree
            | Screen::Timeline,
            Some(r),
        ) => {
            let sessions = r.groups.iter().flat_map(|g| &g.sessions);
            let projects: HashSet<_> = sessions
                .clone()
                .filter_map(|s| s.session.project.as_ref())
                .collect();
            let harnesses: HashSet<_> = sessions.map(|s| s.session.key.harness).collect();
            vec![
                (
                    "⌕",
                    count(r.hit_count, r.partial),
                    if r.partial { "hits · partial" } else { "hits" },
                    '1',
                ),
                ("≣", count(r.session_count, r.partial), "sessions", '4'),
                ("◫", thousands(projects.len()), "projects", '3'),
                (
                    "◉",
                    format!("{}/{total}", harnesses.len()),
                    "harnesses",
                    'S',
                ),
            ]
        }
        (
            Screen::Results
            | Screen::Split
            | Screen::Sources
            | Screen::Settings
            | Screen::Reader
            | Screen::Tree
            | Screen::Timeline,
            None,
        ) => vec![
            ("⌕", "0".into(), "hits", '1'),
            ("≣", "0".into(), "sessions", '4'),
            ("◫", "0".into(), "projects", '3'),
            ("◉", format!("0/{total}"), "harnesses", 'S'),
        ],
        (Screen::Start | Screen::Splash, _) => vec![
            ("≣", thousands(app.stats.sessions), "sessions", '4'),
            (
                "◉",
                format!("{}/{total}", app.stats.harnesses.len()),
                "harnesses",
                'S',
            ),
            ("◫", thousands(app.stats.projects), "projects", '3'),
        ],
    };
    // Right side first: the stats and the index meter give way on narrow terminals.
    let rx = if app.redaction_off() {
        c.rtext(cols - 4, y, "redaction off", p.warn, panel, true)
    } else {
        c.rtext(cols - 4, y, "redaction on", p.faint, panel, false)
    };
    let rx = c.rtext(rx - 1, y, "read-only · ", p.faint, panel, false);
    let mut x = 3;
    for (icon, n, label, go) in stats {
        let w = 2 + width(&n) + 1 + width(label);
        if x + w >= rx - 1 {
            return;
        }
        let x0 = x;
        c.text(x, y, icon, p.accent, panel, false);
        x += 2;
        x += c.text(x, y, &n, p.fg, panel, true) + 1;
        x += c.text(x, y, label, p.dim, panel, false) + 3;
        app.hits.reg(x0, y, x - x0 - 2, 1, Click::Stat(go));
    }
    x += 1;
    let fraction = app.index_fraction();
    let fresh = format!(
        "{}% · {}",
        (fraction * 100.0).floor() as u32,
        aigrep_core::format::ago(app.now(), app.indexed_at)
    );
    if let Some(s) = app.semantic().filter(|s| s.is_catching_up()) {
        // Semantic coverage while catching up: a shorter index bar makes room.
        let pct = format!("{}% · ", (fraction * 100.0).floor() as u32);
        let sem = format!("semantic {}%", coverage_pct(s));
        if x + 13 + width(&pct) + width(&sem) >= rx - 1 {
            return;
        }
        c.text(x, y, "index", p.dim, panel, false);
        x += 6;
        c.bar(x, y, fraction, 6, p.accent, panel);
        x += 7;
        x += c.text(x, y, &pct, p.dim, panel, false);
        c.text(x, y, &sem, p.warn, panel, false);
        return;
    }
    if x + 19 + width(&fresh) >= rx - 1 {
        return;
    }
    c.text(x, y, "index", p.dim, panel, false);
    x += 6;
    c.bar(x, y, fraction, 12, p.accent, panel);
    x += 13;
    c.text(x, y, &fresh, p.dim, panel, false);
}

pub fn toast(c: &mut Canvas, app: &App) {
    let Some(t) = app.toast() else { return };
    let p = c.p;
    let (icon, col) = match t.kind {
        ToastKind::Warn => ('⚠', p.warn),
        ToastKind::Info => ('›', p.info),
        ToastKind::Good => ('✓', p.good),
    };
    let msg = clip(&t.text, 90.min(c.cols() - 14));
    let w = width(&msg) + 8;
    let (x, y) = (c.cols() - 3 - w, c.rows() - 8);
    c.fill(x, y, w, 3, p.panel);
    c.boxed(Rect32::new(x, y, w, 3), None, col, col, false);
    c.put(x + 2, y + 1, icon, col, Some(p.panel), true);
    c.text(x + 4, y + 1, &msg, p.fg, Some(p.panel), false);
}
