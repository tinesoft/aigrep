//! Seam 2: the Search settings (match mode, default date range, sessions per group) and what
//! they change in the query bar and the Results layout.

mod common;

use aigrep::app::Outcome;
use aigrep::config::{After, Config, PerGroup};
use aigrep_core::MatchMode;
use common::{config_text, selected_row, Harness};
use ratatui::crossterm::event::KeyCode;

/// Moves the Settings selection down to the row labelled `label`.
fn select(h: &mut Harness, label: &str) {
    for _ in 0..40 {
        if selected_row(h).contains(label) {
            return;
        }
        h.key(KeyCode::Down);
    }
    panic!("no setting `{label}`:\n{}", h.screen());
}

fn config(edit: impl FnOnce(&mut Config)) -> Config {
    let mut c = Config::default();
    edit(&mut c);
    c
}

fn session_count(h: &Harness) -> usize {
    match h.app.outcome() {
        Outcome::Hits(r) => r.groups.iter().map(|g| g.sessions.len()).sum(),
        _ => 0,
    }
}

#[test]
fn the_search_rows_write_mode_after_and_per_group_under_search() {
    let mut h = Harness::new();
    h.key(KeyCode::Esc); // leave typing: single keys act
    h.key(KeyCode::Char('s'));

    select(&mut h, "match mode");
    assert!(selected_row(&mut h).contains("◂ literal ▸"));
    h.key(KeyCode::Right);
    assert!(selected_row(&mut h).contains("◂ regex ▸"));
    assert_eq!(config_text(&h).trim_start(), "[search]\nmode = \"regex\"\n");

    select(&mut h, "default date range");
    assert!(selected_row(&mut h).contains("◂ any time ▸"));
    h.key(KeyCode::Right);
    assert!(selected_row(&mut h).contains("◂ 90 days ▸"));
    h.key(KeyCode::Left);
    h.key(KeyCode::Left);
    assert!(selected_row(&mut h).contains("◂ 7 days ▸"), "wraps round");

    select(&mut h, "sessions per group");
    assert!(selected_row(&mut h).contains("◂ 3 ▸"));
    h.key(KeyCode::Right);
    assert!(selected_row(&mut h).contains("◂ 5 ▸"));
    assert_eq!(
        config_text(&h).trim_start(),
        "[search]\nmode = \"regex\"\nafter = \"7d\"\nper_group = 5\n"
    );
}

#[test]
fn a_new_run_starts_in_the_saved_mode_and_tab_changes_only_this_run() {
    let mut h = Harness::with_config(config(|c| c.search.mode = MatchMode::Regex));
    assert_eq!(h.app.mode(), MatchMode::Regex);
    h.search("rate limit");
    h.key(KeyCode::Tab);
    assert_eq!(h.app.mode(), MatchMode::Fuzzy);
    let saved = Config::load(&h.aigrep_home.path().join("config.toml"));
    assert_eq!(saved.search.mode, MatchMode::Regex);
}

#[test]
fn changing_the_mode_in_settings_changes_the_current_run_too() {
    let mut h = Harness::new();
    h.search("rate limit");
    h.key(KeyCode::Char('s'));
    select(&mut h, "match mode");
    h.key(KeyCode::Right);
    h.key(KeyCode::Esc);
    assert_eq!(h.app.mode(), MatchMode::Regex);
}

#[test]
fn a_saved_range_hides_older_sessions_and_a_typed_after_or_before_wins() {
    let mut any = Harness::new();
    any.search("rate limit");
    let all = session_count(&any);

    let mut h = Harness::with_config(config(|c| c.search.after = After::Days30));
    h.search("rate limit");
    assert_eq!(
        h.app.query(),
        "rate limit",
        "the query text is never changed"
    );
    let recent = session_count(&h);
    assert!(recent < all, "{recent} of {all}");

    for typed in [
        "rate limit after:52w",
        "rate limit after:2020-01-01",
        "rate limit before:2027-01-01",
    ] {
        let mut h = Harness::with_config(config(|c| c.search.after = After::Days30));
        h.search(typed);
        assert_eq!(session_count(&h), all, "{typed}");
    }
}

#[test]
fn the_query_bar_shows_the_default_range_faintly() {
    let mut h = Harness::with_config(config(|c| c.search.after = After::Days30));
    h.search("rate limit");
    let (x, y) = h.find("after:30d · default").expect("default range shown");
    let p = h.app.palette();
    assert_eq!(h.draw()[(x, y)].fg, p.faint);
    insta::assert_snapshot!(h.screen());

    // A typed range replaces it.
    h.key(KeyCode::Char('/'));
    h.chars(" after:2020-01-01");
    h.key(KeyCode::Enter);
    assert!(h.find("· default").is_none(), "{}", h.screen());
}

#[test]
fn changing_the_range_in_settings_reruns_the_current_query() {
    let mut h = Harness::new();
    h.search("rate limit");
    let all = session_count(&h);
    h.key(KeyCode::Char('s'));
    select(&mut h, "default date range");
    h.key(KeyCode::Left); // 7 days
    h.key(KeyCode::Esc);
    assert!(session_count(&h) < all);
}

/// Moves the Results selection down to the row holding `text`.
fn select_row_with(h: &mut Harness, text: &str) {
    for _ in 0..60 {
        if h.screen()
            .lines()
            .any(|l| l.starts_with("   │▌") && l.contains(text))
        {
            return;
        }
        h.key(KeyCode::Down);
    }
    panic!("no row with `{text}`:\n{}", h.screen());
}

#[test]
fn results_groups_show_the_saved_sessions_per_group_and_l_loads_that_many_more() {
    // 13 Claude Code sessions mention "rate limit".
    let five = config(|c| c.search.per_group = PerGroup::Five);
    let mut h = Harness::with_sessions_config(10, 1, five);
    h.search("rate limit");
    select_row_with(&mut h, "… 8 more sessions   l load 5 more");
    insta::assert_snapshot!(h.screen());
    h.key(KeyCode::Char('l'));
    select_row_with(&mut h, "… 3 more sessions   l load 5 more");

    let ten = config(|c| c.search.per_group = PerGroup::Ten);
    let mut h = Harness::with_sessions_config(10, 1, ten);
    h.search("rate limit");
    select_row_with(&mut h, "… 3 more sessions   l load 10 more");
}

#[test]
fn the_split_date_counts_ignore_the_default_range() {
    let date_line = |after: After| {
        let mut h = Harness::with_config(config(|c| c.search.after = after));
        h.search("rate limit");
        h.key(KeyCode::Char('2'));
        let screen = h.screen();
        let line = screen.lines().find(|l| l.contains("last 90 days"));
        line.expect("the date facets").to_string()
    };
    assert_eq!(date_line(After::Days30), date_line(After::Any));
}

#[test]
fn while_semantic_search_is_off_a_saved_semantic_mode_starts_in_literal() {
    let h = Harness::with_config(config(|c| c.search.mode = MatchMode::Semantic));
    assert_eq!(h.app.mode(), MatchMode::Literal);
}

#[test]
fn while_semantic_search_is_off_neither_tab_nor_settings_reach_it() {
    let mut h = Harness::new();
    h.search("rate limit");
    let mut seen = vec![];
    for _ in 0..4 {
        h.key(KeyCode::Tab);
        seen.push(h.app.mode());
    }
    assert!(!seen.contains(&MatchMode::Semantic), "{seen:?}");

    h.key(KeyCode::Esc);
    h.key(KeyCode::Char('s'));
    select(&mut h, "match mode");
    for _ in 0..4 {
        h.key(KeyCode::Right);
        assert!(!selected_row(&mut h).contains("semantic"), "{}", h.screen());
    }
}
