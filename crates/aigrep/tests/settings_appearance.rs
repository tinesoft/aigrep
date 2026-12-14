//! Seam 2: the Appearance defaults (open on, results layout, group results by, sort sessions
//! by), saved under `[ui]` and applied on launch.

mod common;

use aigrep::app::Screen;
use aigrep::config::{Config, Layout, OpenOn, StoredSearch};
use aigrep_core::{Grouping, MatchMode, Sort};
use common::{config_text, selected_row, Harness};
use ratatui::crossterm::event::KeyCode;

fn config(f: impl FnOnce(&mut Config)) -> Config {
    let mut c = Config::default();
    f(&mut c);
    c
}

fn recent(q: &str) -> StoredSearch {
    StoredSearch {
        query: q.into(),
        mode: MatchMode::Literal,
        at: Some("2026-12-09T10:00:00+00:00".into()),
    }
}

/// Settings opened from Start, with the `n`th row (0 = theme) selected.
fn settings_at(h: &mut Harness, n: usize) {
    h.key(KeyCode::Char('s'));
    for _ in 0..n {
        h.key(KeyCode::Down);
    }
}

#[test]
fn open_on_steps_and_writes_ui_open_on() {
    let mut h = Harness::new();
    settings_at(&mut h, 2);
    assert!(selected_row(&mut h).contains("open on"), "{}", h.screen());
    assert!(
        selected_row(&mut h).contains("◂ start screen ▸"),
        "{}",
        h.screen()
    );
    h.key(KeyCode::Right);
    assert!(selected_row(&mut h).contains("◂ last layout ▸"));
    assert!(
        config_text(&h).contains("[ui]\nopen_on = \"last\""),
        "{}",
        config_text(&h)
    );
    h.key(KeyCode::Right);
    assert!(selected_row(&mut h).contains("◂ start screen ▸"));
    assert!(!config_text(&h).contains("open_on"), "{}", config_text(&h));
}

#[test]
fn results_layout_steps_writes_ui_layout_and_a_search_from_start_opens_in_it() {
    let mut h = Harness::new();
    settings_at(&mut h, 3);
    assert!(selected_row(&mut h).contains("results layout"));
    assert!(selected_row(&mut h).contains("◂ results ▸"));
    h.key(KeyCode::Right);
    h.key(KeyCode::Right);
    assert!(selected_row(&mut h).contains("◂ tree ▸"));
    assert!(
        config_text(&h).contains("layout = \"tree\""),
        "{}",
        config_text(&h)
    );
    h.key(KeyCode::Left);
    h.key(KeyCode::Left);
    h.key(KeyCode::Left);
    assert!(selected_row(&mut h).contains("◂ timeline ▸"));

    h.key(KeyCode::Esc);
    assert_eq!(h.app.screen(), Screen::Start);
    h.search("rate limit");
    assert_eq!(h.app.screen(), Screen::Timeline);
}

#[test]
fn a_saved_layout_is_where_a_search_from_start_lands() {
    for (layout, screen) in [
        (Layout::Results, Screen::Results),
        (Layout::Split, Screen::Split),
        (Layout::Tree, Screen::Tree),
        (Layout::Timeline, Screen::Timeline),
    ] {
        let mut h = Harness::with_config(config(|c| c.ui.layout = layout));
        assert_eq!(h.app.screen(), Screen::Start);
        h.search("rate limit");
        assert_eq!(h.app.screen(), screen);
    }
}

#[test]
fn changing_the_layout_from_a_layout_returns_to_the_new_one() {
    let mut h = Harness::new();
    h.search("rate limit");
    settings_at(&mut h, 3);
    h.key(KeyCode::Right);
    h.key(KeyCode::Esc);
    assert_eq!(h.app.screen(), Screen::Split);
}

#[test]
fn a_saved_grouping_and_sort_are_what_the_first_frame_shows() {
    let mut h = Harness::with_config(config(|c| {
        c.ui.group_by = Grouping::Project;
        c.ui.sort = Sort::Newest;
    }));
    h.search("rate limit");
    let screen = h.screen();
    assert!(
        screen.contains("Results · grouped by project · newest first"),
        "{screen}"
    );
}

#[test]
fn group_and_sort_rows_write_the_default_and_change_the_current_run() {
    let mut h = Harness::new();
    h.search("rate limit");
    settings_at(&mut h, 4);
    assert!(selected_row(&mut h).contains("group results by"));
    assert!(selected_row(&mut h).contains("◂ harness ▸"));
    h.key(KeyCode::Right);
    assert!(selected_row(&mut h).contains("◂ project ▸"));
    h.key(KeyCode::Down);
    assert!(selected_row(&mut h).contains("sort sessions by"));
    assert!(selected_row(&mut h).contains("◂ relevance ▸"));
    h.key(KeyCode::Left);
    assert!(selected_row(&mut h).contains("◂ oldest ▸"));
    let text = config_text(&h);
    assert!(
        text.contains("group_by = \"project\"\nsort = \"oldest\""),
        "{text}"
    );

    h.key(KeyCode::Esc);
    let screen = h.screen();
    assert!(
        screen.contains("Results · grouped by project · oldest first"),
        "{screen}"
    );
}

#[test]
fn g_and_o_change_only_the_current_run() {
    let mut h = Harness::with_config(config(|c| c.ui.group_by = Grouping::Day));
    h.search("rate limit");
    let before = config_text(&h);
    h.key(KeyCode::Char('g'));
    h.key(KeyCode::Char('o'));
    let screen = h.screen();
    assert!(
        screen.contains("Results · ungrouped · newest first"),
        "{screen}"
    );
    assert_eq!(config_text(&h), before);
    assert!(before.contains("group_by = \"day\""), "{before}");
    assert!(!before.contains("sort"), "{before}");
}

#[test]
fn open_on_last_layout_launches_into_the_layout_with_the_most_recent_search() {
    let mut h = Harness::with_config(config(|c| {
        c.ui.open_on = OpenOn::Last;
        c.ui.layout = Layout::Tree;
        c.recent = vec![recent("rate limit"), recent("kubeconfig")];
    }));
    assert_eq!(h.app.screen(), Screen::Tree);
    assert_eq!(h.app.query(), "rate limit");
    let screen = h.screen();
    assert!(screen.contains("⌕  rate limit"), "{screen}");
}

#[test]
fn open_on_last_layout_without_a_recent_search_opens_the_layout_with_no_query() {
    let mut h = Harness::with_config(config(|c| {
        c.ui.open_on = OpenOn::Last;
        c.ui.layout = Layout::Split;
    }));
    assert_eq!(h.app.screen(), Screen::Split);
    assert_eq!(h.app.query(), "");
    h.screen();
}

#[test]
fn open_on_last_layout_with_searches_not_remembered_opens_with_no_query() {
    let mut h = Harness::with_config(config(|c| {
        c.ui.open_on = OpenOn::Last;
        c.privacy.history = false;
        c.recent = vec![recent("rate limit")];
    }));
    assert_eq!(h.app.screen(), Screen::Results);
    assert_eq!(h.app.query(), "");
    let screen = h.screen();
    assert!(screen.contains("search · typing"), "{screen}");
}
