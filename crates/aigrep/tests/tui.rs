//! Seam 2: the TUI `App` over a core opened on fixtures, drawn at 132×40 with `TestBackend`.

mod common;

use common::Harness;

#[test]
fn start_screen() {
    let mut h = Harness::new();
    let screen = h.screen();
    assert!(screen.contains("a i g r e p"));
    assert!(screen.contains("search everything you ever asked your AI agents"));
    assert!(screen.contains("search 13 sessions · 4 harnesses"));
    insta::assert_snapshot!(screen);
}

use aigrep::app::{Control, Modal, Screen};
use ratatui::crossterm::event::KeyCode;

#[test]
fn results_screen() {
    let mut h = Harness::new();
    h.search("rate limit");
    assert_eq!(h.app.screen(), Screen::Results);
    let screen = h.screen();
    assert!(screen.contains("Results · grouped by harness · relevance ↓"));
    assert!(screen.contains("context ±3"));
    insta::assert_snapshot!(screen);
}

#[test]
fn typing_on_start_previews_the_hit_count() {
    let mut h = Harness::new();
    h.chars("rate limit");
    assert_eq!(h.app.screen(), Screen::Start);
    assert!(h.screen().contains("5 hits ↵"));
}

#[test]
fn enter_on_an_empty_start_box_runs_the_default_query() {
    let mut h = Harness::new();
    h.key(KeyCode::Enter);
    assert_eq!(h.app.screen(), Screen::Results);
    assert_eq!(h.app.query(), "rate limit after:90d");
}

#[test]
fn arrows_pick_a_suggestion_and_enter_runs_it() {
    let mut h = Harness::new();
    h.key(KeyCode::Down);
    h.key(KeyCode::Down);
    h.key(KeyCode::Enter);
    assert_eq!(h.app.query(), "\"retry storm\" role:agent");
}

#[test]
fn clicking_a_suggestion_runs_it() {
    let mut h = Harness::new();
    h.click_text("panic!");
    assert_eq!(h.app.query(), "panic!\\(.*\\)");
    assert_eq!(h.app.mode().name(), "regex");
    assert_eq!(h.app.screen(), Screen::Results);
}

#[test]
fn browse_shortcuts_open_results_with_the_default_query() {
    let mut h = Harness::new();
    h.click_text("1 results");
    assert_eq!(h.app.screen(), Screen::Results);
    assert_eq!(h.app.query(), "rate limit after:90d");

    let mut h = Harness::new();
    h.key(KeyCode::Esc);
    h.key(KeyCode::Char('1'));
    assert_eq!(h.app.screen(), Screen::Results);
}

#[test]
fn query_box_highlights_facet_keys_values_and_invalid_tokens() {
    let mut h = Harness::new();
    h.search("rate harness:cla role:nope");
    let buf = h.draw();
    let (x, y) = h.find("harness:cla").unwrap();
    let p = h.app.palette();
    assert_eq!(buf[(x, y)].fg, p.accent, "facet key");
    assert_eq!(buf[(x + 8, y)].fg, p.fg, "facet value");
    let (x, _) = h.find("nope").unwrap();
    assert_eq!(buf[(x, y)].fg, p.bad, "invalid value");
    let (x, _) = h.find("rate ").unwrap();
    assert_eq!(buf[(x, y)].fg, p.fg, "free text");
}

#[test]
fn regex_error_state() {
    let mut h = Harness::new();
    h.key(KeyCode::Tab);
    h.search("rate(");
    let screen = h.screen();
    assert!(screen.contains("error hits"), "{screen}");
    assert!(screen.contains("✗ invalid regex"), "{screen}");
    insta::assert_snapshot!(screen);
}

#[test]
fn no_hit_state() {
    let mut h = Harness::new();
    h.search("zebra crossing");
    let screen = h.screen();
    assert!(screen.contains("no hits · try fewer facets or fuzzy mode (tab)"));
    insta::assert_snapshot!(screen);
}

#[test]
fn empty_query_state() {
    let mut h = Harness::new();
    h.search("rate");
    h.key(KeyCode::Char('/'));
    h.ctrl('u');
    let screen = h.screen();
    assert!(screen.contains("type a query — every session from 19 harnesses is searchable"));
    insta::assert_snapshot!(screen);
}

#[test]
fn esc_on_an_empty_query_returns_to_start() {
    let mut h = Harness::new();
    h.search("rate");
    h.key(KeyCode::Char('/'));
    h.ctrl('u');
    h.key(KeyCode::Esc);
    assert_eq!(h.app.screen(), Screen::Start);
}

#[test]
fn typing_in_the_focused_query_box_reruns_the_search() {
    let mut h = Harness::new();
    h.search("rate");
    h.key(KeyCode::Char('/'));
    assert!(h.screen().contains("search · typing"));
    h.chars(" trips");
    h.key(KeyCode::Enter);
    assert_eq!(h.app.query(), "rate trips");
    assert!(h.screen().contains("1 hits") || h.screen().contains("│ 1 hits"));
}

#[test]
fn tab_cycles_the_match_mode_and_semantic_is_off() {
    let mut h = Harness::new();
    h.search("rate");
    h.key(KeyCode::Tab);
    assert_eq!(h.app.mode().name(), "regex");
    h.click_text(" fuzzy ");
    assert_eq!(h.app.mode().name(), "fuzzy");
    h.click_text(" semantic ");
    assert_eq!(h.app.mode().name(), "fuzzy");
    assert!(h
        .screen()
        .contains("semantic search is off · enable with aigrep index --semantic"));
}

#[test]
fn g_cycles_grouping_and_o_cycles_sort() {
    let mut h = Harness::new();
    h.search("rate limit");
    h.key(KeyCode::Char('g'));
    let screen = h.screen();
    assert!(screen.contains("Results · grouped by project"));
    insta::assert_snapshot!("grouped_by_project", screen);
    h.key(KeyCode::Char('g'));
    assert!(h.screen().contains("Results · grouped by day"));
    h.key(KeyCode::Char('g'));
    assert!(h.screen().contains("Results · ungrouped"));
    h.key(KeyCode::Char('g'));
    assert!(h.screen().contains("Results · grouped by harness"));

    h.key(KeyCode::Char('o'));
    let screen = h.screen();
    assert!(screen.contains("· newest first"));
    assert!(screen.contains("sort · newest"));
    h.key(KeyCode::Char('o'));
    assert!(h.screen().contains("· oldest first"));
}

#[test]
fn n_and_shift_n_jump_between_hit_rows() {
    let mut h = Harness::new();
    h.search("rate limit");
    assert!(h.row(12).contains("▌       ▸  Why does"));
    h.key(KeyCode::Char('n'));
    assert!(h.row(13).starts_with("   │▌"));
    h.key(KeyCode::Char('n'));
    h.key(KeyCode::Char('n'));
    // skips the session row
    assert!(h.row(16).starts_with("   │▌"), "{}", h.screen());
    h.key(KeyCode::Char('N'));
    assert!(h.row(14).starts_with("   │▌"));
}

#[test]
fn h_folds_and_l_unfolds() {
    let mut h = Harness::new();
    h.search("rate limit");
    h.key(KeyCode::Char('h'));
    // the hit's session folds and gets the selection
    assert!(
        h.row(11).contains("▌   ▸ 2026-11-02 14:03"),
        "{}",
        h.screen()
    );
    assert!(!h.row(12).contains("Why does the API client"));
    h.key(KeyCode::Char('h'));
    assert!(h.row(10).contains("▸  cla "), "{}", h.screen());
    h.key(KeyCode::Char('l'));
    assert!(h.row(10).contains("▾  cla "));
    // clicking the selected group row folds it again
    h.click(20, 10);
    assert!(h.row(10).contains("▸  cla "));
}

#[test]
fn clicking_a_harness_chip_toggles_its_facet() {
    let mut h = Harness::new();
    h.search("rate limit");
    h.click(8, 10);
    assert_eq!(h.app.query(), "rate limit harness:cla");
    h.click(8, 10);
    assert_eq!(h.app.query(), "rate limit");
}

#[test]
fn clicking_a_row_selects_it() {
    let mut h = Harness::new();
    h.search("rate limit");
    h.click(30, 17);
    assert!(h.row(17).starts_with("   │▌"));
    assert!(h.screen().contains("/tmp/gone · 22222222"));
}

#[test]
fn help_modal() {
    let mut h = Harness::new();
    h.search("rate limit");
    h.key(KeyCode::Char('?'));
    assert_eq!(h.app.modal(), Some(Modal::Help));
    let screen = h.screen();
    assert!(screen.contains("aigrep · keys"));
    insta::assert_snapshot!(screen);
    h.key(KeyCode::Esc);
    assert_eq!(h.app.modal(), None);
    h.key(KeyCode::Char('?'));
    h.click(0, 0);
    assert_eq!(h.app.modal(), None, "a click outside closes it");
}

#[test]
fn quit_modal() {
    let mut h = Harness::new();
    h.search("rate limit");
    assert_eq!(h.key(KeyCode::Char('q')), Control::Continue);
    let screen = h.screen();
    assert!(screen.contains("Nothing was changed — aigrep is read-only."));
    insta::assert_snapshot!(screen);
    h.click_text("[esc] stay");
    assert_eq!(h.app.modal(), None);
    h.key(KeyCode::Char('q'));
    assert_eq!(h.click_text("[q] quit"), Control::Quit);
    assert_eq!(
        h.app.summary(),
        "aigrep · 5 hits in 3 sessions · read-only, nothing changed"
    );
}

#[test]
fn modal_dims_the_frame_behind_it() {
    let mut h = Harness::new();
    h.search("rate limit");
    let before = h.draw()[(4, 0)].fg;
    h.key(KeyCode::Char('q'));
    let after = h.draw()[(4, 0)].fg;
    assert_ne!(before, after);
}

#[test]
fn theme_and_accent_toggle_and_are_remembered() {
    let mut h = Harness::new();
    h.search("rate limit");
    h.key(KeyCode::Char('t'));
    h.key(KeyCode::Char('A'));
    assert!(h.screen().contains("◗ light  ◆ indigo"));
    let path = h.aigrep_home.path().join("config.toml");
    let cfg = aigrep::config::Config::load(&path);
    assert_eq!(cfg.ui.theme, aigrep::theme::ThemeMode::Light);
    assert_eq!(cfg.ui.accent, aigrep::theme::Accent::Indigo);
    // header toggles are clickable too
    h.click_text("◗ light");
    h.click_text("◆ indigo");
    assert!(h.screen().contains("◖ dark  ◆ amber"));

    let h2 = Harness::with_config(cfg);
    assert_eq!(h2.app.config().ui.accent, aigrep::theme::Accent::Indigo);
}

#[test]
fn light_indigo_results() {
    let mut cfg = aigrep::config::Config::default();
    cfg.ui.theme = aigrep::theme::ThemeMode::Light;
    cfg.ui.accent = aigrep::theme::Accent::Indigo;
    let mut h = Harness::with_config(cfg);
    h.search("rate limit");
    let buf = h.draw();
    assert_eq!(buf[(0, 0)].bg, ratatui::style::Color::Rgb(0xeb, 0xe7, 0xdd));
    assert_eq!(buf[(8, 0)].fg, ratatui::style::Color::Rgb(0x51, 0x59, 0xd4));
}

#[test]
fn status_bar_stats_and_hints_are_clickable() {
    let mut h = Harness::new();
    h.search("rate limit");
    h.click_text("? help");
    assert_eq!(h.app.modal(), Some(Modal::Help));
    h.key(KeyCode::Esc);
    h.click_text("/ search");
    assert!(h.screen().contains("search · typing"));
    h.key(KeyCode::Esc);
    h.click_text("⌕ 5 hits");
    assert_eq!(h.app.screen(), Screen::Results);
    h.click_text("(◉)");
    assert_eq!(h.app.screen(), Screen::Start);
}

#[test]
fn saved_and_recent_searches_show_on_start() {
    let mut cfg = aigrep::config::Config::default();
    cfg.saved.push(aigrep::config::StoredSearch {
        query: "flaky test after:7d".into(),
        mode: aigrep_core::MatchMode::Literal,
        at: None,
    });
    cfg.recent.push(aigrep::config::StoredSearch {
        query: "retry storm".into(),
        mode: aigrep_core::MatchMode::Fuzzy,
        at: Some("2026-12-07T12:00:00Z".into()),
    });
    let mut h = Harness::with_config(cfg);
    let screen = h.screen();
    assert!(screen.contains("★ flaky test after:7d"), "{screen}");
    assert!(screen.contains("◷ retry storm"), "{screen}");
    assert!(screen.contains("3d"), "{screen}");
    // an empty box runs the latest recent search
    h.key(KeyCode::Enter);
    assert_eq!(h.app.query(), "retry storm");
}

#[test]
fn too_small_terminal() {
    let mut h = Harness::new();
    h.resize(60, 20);
    let screen = h.screen();
    assert!(screen.contains("terminal too small"));
    assert!(screen.contains("aigrep needs 80×24 · this one is 60×20"));
}

#[test]
fn degrades_at_80_by_24() {
    let mut h = Harness::new();
    h.resize(80, 24);
    let start = h.screen();
    assert!(start.contains("search 13 sessions"));
    h.search("rate limit");
    let screen = h.screen();
    assert!(screen.contains("Results · grouped by harness"));
    assert!(screen.contains("Rate Limit error?"), "{screen}");
    insta::assert_snapshot!(screen);
}

#[test]
fn toasts_go_away_after_a_while() {
    let mut h = Harness::new();
    h.search("rate limit");
    h.key(KeyCode::Char('o'));
    assert!(h.app.toast().is_some());
    for _ in 0..30 {
        h.app.tick();
    }
    assert!(h.app.toast().is_none());
}

/// Moves the selection down until the selected row contains `text`.
fn select_row_with(h: &mut Harness, text: &str) -> u16 {
    for _ in 0..60 {
        let screen = h.screen();
        if let Some(y) = screen
            .lines()
            .position(|l| l.starts_with("   │▌") && l.contains(text))
        {
            return y as u16;
        }
        h.key(KeyCode::Down);
    }
    panic!("no row with `{text}`:\n{}", h.screen());
}

#[test]
fn more_sessions_load_three_at_a_time() {
    // `[search] per_group` defaults to 3 (tests/settings_search.rs covers 5 and 10).
    let mut h = Harness::with_sessions(10, 1);
    h.search("rate limit");
    select_row_with(&mut h, "… 10 more sessions   l load 3 more");
    h.key(KeyCode::Char('l'));
    // clicking the selected "more" row loads more too
    for more in [
        "… 7 more sessions",
        "… 4 more sessions",
        "… 1 more session ",
    ] {
        let y = select_row_with(&mut h, more);
        h.click(20, y);
    }
    assert!(!h.screen().contains("l load 3 more"), "{}", h.screen());
}

#[test]
fn groups_past_the_fourth_start_folded() {
    let mut h = Harness::with_sessions(6, 6);
    h.search("rate limit");
    h.key(KeyCode::Char('g'));
    insta::assert_snapshot!(h.screen());
    select_row_with(&mut h, "▾ /tmp/extra-2");
    select_row_with(&mut h, "▸ /tmp/extra-3");
}

#[test]
fn results_across_harnesses() {
    let mut h = Harness::new();
    h.search("retry");
    insta::assert_snapshot!(h.screen());
}

#[test]
fn a_facet_only_query_lists_the_sessions_it_admits() {
    let mut h = Harness::new();
    h.search("harness:cdx");
    let sessions = h.app.outcome().results().map_or(0, |r| r.session_count);
    assert!(sessions > 0, "{}", h.screen());
    let screen = h.screen();
    assert!(!screen.contains("type a query"), "{screen}");
    assert!(!screen.contains("no hits"), "{screen}");
    assert!(screen.contains("▾  cdx  Codex CLI"), "{screen}");
    assert!(screen.contains("0 hits · 4 sessions"), "{screen}");
}

#[test]
fn sessions_past_the_hit_budget_load_their_hits_when_shown() {
    // 600 one-hit sessions: past the 500-hit budget, the oldest are listed without hits.
    let mut h = Harness::with_sessions(600, 1);
    h.search("rate limit");
    h.key(KeyCode::Char('g'));
    h.key(KeyCode::Char('g'));
    // By day: day groups tie on hits and the oldest days come first, but the budget went to the
    // most relevant (newest) sessions. The shown sessions load their hits.
    assert!(h.screen().contains("grouped by day"));
    let rows = h.app.rows();
    let groups = h.app.outcome().groups();
    for row in &rows {
        if let aigrep::app::Row::Session {
            g,
            s,
            folded: false,
        } = *row
        {
            let sr = &groups[g].sessions[s];
            assert!(
                !sr.hits.is_empty(),
                "{} has {} hits, none loaded",
                sr.session.key.id,
                sr.hit_count
            );
        }
    }
}

#[test]
fn a_partial_search_says_its_counts_are_lower_bounds() {
    // `ra` is too short for the index: the scan stops at the hit budget, newest sessions first.
    let mut h = Harness::with_sessions(600, 1);
    h.chars("ra");
    assert!(h.screen().contains("≥"), "{}", h.screen());
    h.key(KeyCode::Enter);
    assert!(h.app.outcome().results().unwrap().partial);
    let screen = h.screen();
    let status = screen.lines().rev().find(|l| l.contains("⌕")).unwrap();
    assert!(status.contains("hits · partial"), "{status}");
    insta::assert_snapshot!(screen);
}

// ---------- Start screen: typing vs not typing ----------

#[test]
fn typing_on_start_takes_shortcut_letters_as_query_text() {
    let mut h = Harness::new();
    h.chars("s1S?:`q settings");
    assert_eq!(h.app.screen(), Screen::Start);
    assert!(h.app.modal().is_none());
    assert_eq!(h.app.query(), "s1S?:`q settings");
}

#[test]
fn esc_on_start_leaves_typing_and_keeps_the_query_so_shortcuts_act() {
    let mut h = Harness::new();
    h.chars("rate");
    h.key(KeyCode::Esc);
    assert_eq!(h.app.query(), "rate");
    h.key(KeyCode::Char('s'));
    assert_eq!(h.app.screen(), Screen::Settings);
}

#[test]
fn a_second_esc_on_start_clears_the_query() {
    let mut h = Harness::new();
    h.chars("rate");
    h.key(KeyCode::Esc);
    h.key(KeyCode::Esc);
    assert_eq!(h.app.query(), "");
    assert_eq!(h.app.screen(), Screen::Start);
}

#[test]
fn slash_on_start_types_again() {
    let mut h = Harness::new();
    h.chars("rate");
    h.key(KeyCode::Esc);
    h.key(KeyCode::Char('/'));
    h.chars(" s");
    assert_eq!(h.app.query(), "rate s");
}

#[test]
fn clicking_the_start_box_types_again_and_clicking_away_leaves() {
    let mut h = Harness::new();
    h.click_text("a i g r e p");
    h.key(KeyCode::Char('?'));
    assert_eq!(h.app.modal(), Some(Modal::Help));
    h.key(KeyCode::Esc);
    h.click_text("search 13 sessions");
    h.chars("s");
    assert_eq!(h.app.query(), "s");
}

#[test]
fn shortcuts_on_start_act_whatever_the_query_holds() {
    let mut h = Harness::new();
    h.chars("rate");
    h.key(KeyCode::Esc);
    h.key(KeyCode::Char('q'));
    assert_eq!(h.app.modal(), Some(Modal::Quit));
    h.key(KeyCode::Esc);
    h.key(KeyCode::Char('2'));
    assert_eq!(h.app.screen(), Screen::Split);
    assert_eq!(h.app.query(), "rate");
}

#[test]
fn returning_to_start_is_typing() {
    let mut h = Harness::new();
    h.search("rate");
    h.key(KeyCode::Char('H'));
    assert_eq!(h.app.screen(), Screen::Start);
    h.chars("s");
    assert_eq!(h.app.query(), "s");

    let mut h = Harness::new();
    h.key(KeyCode::Esc);
    h.key(KeyCode::Char('s'));
    assert_eq!(h.app.screen(), Screen::Settings);
    h.key(KeyCode::Esc);
    assert_eq!(h.app.screen(), Screen::Start);
    h.chars("s");
    assert_eq!(h.app.query(), "s");
}

#[test]
fn a_footer_button_acts_while_typing_on_start() {
    let mut h = Harness::new();
    h.chars("rate");
    h.click_text("settings");
    assert_eq!(h.app.screen(), Screen::Settings);
}

#[test]
fn start_footer_and_box_show_whether_keys_type() {
    let mut h = Harness::new();
    let screen = h.screen();
    assert!(
        screen.contains("search 13 sessions · 4 harnesses · typing"),
        "{screen}"
    );
    assert!(
        screen.contains("type query  ·  enter search  ·  tab mode: literal  ·  esc leave"),
        "{screen}"
    );
    h.key(KeyCode::Esc);
    let screen = h.screen();
    assert!(!screen.contains("· typing"), "{screen}");
    assert!(screen.contains("press / to type"), "{screen}");
    assert!(
        screen.contains("/ type  ·  enter search  ·  ↑↓ suggestion  ·  S sources  ·  q quit"),
        "{screen}"
    );
}
