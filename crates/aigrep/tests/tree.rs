//! Seam 2: layout 3, the Tree (`drawTree`), and saved and recent searches.

mod common;

use aigrep::app::Screen;
use common::Harness;
use ratatui::crossterm::event::KeyCode;

/// "rate limit" in the Tree.
fn tree() -> Harness {
    let mut h = Harness::new();
    h.search("rate limit");
    h.key(KeyCode::Char('3'));
    h
}

#[test]
fn three_opens_the_tree() {
    let mut h = tree();
    assert_eq!(h.app.screen(), Screen::Tree);
    let screen = h.screen();
    assert!(screen.contains("3/4  Tree"), "{screen}");
    assert!(
        screen.contains("Tree · harness › project › session › hit"),
        "{screen}"
    );
    insta::assert_snapshot!(screen);
}

/// The project panel's lines, right of the tree.
fn panel(h: &mut Harness) -> String {
    h.screen()
        .lines()
        .map(|l| l.chars().skip(80).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn h_and_l_close_and_open_rows_and_climb_to_the_parent() {
    let mut h = tree();
    // On the first hit; h climbs to its session, then closes it.
    h.key(KeyCode::Char('h'));
    assert!(
        h.screen().contains("▌       ▾ 2026-11-02 14:03"),
        "{}",
        h.screen()
    );
    h.key(KeyCode::Char('h'));
    let screen = h.screen();
    assert!(screen.contains("▌       ▸ 2026-11-02 14:03"), "{screen}");
    assert!(!screen.contains("├ ▸  …e API client"), "{screen}");
    h.key(KeyCode::Char('l'));
    assert!(h.screen().contains("├ ▸  …e API client"));
    // Down to the closed orphan project, open it: its session shows.
    for _ in 0..5 {
        h.key(KeyCode::Down);
    }
    assert!(
        h.screen().contains("▌    ▸ /tmp/gone ✗ orphaned"),
        "{}",
        h.screen()
    );
    h.key(KeyCode::Right);
    assert!(h.screen().contains("▌    ▾ /tmp/gone ✗ orphaned"));
    h.key(KeyCode::Down);
    assert!(
        h.screen().contains("▌       ▸ 2026-10-20"),
        "{}",
        h.screen()
    );
}

#[test]
fn an_orphaned_project_disables_the_actions_and_offers_aikill() {
    let mut h = tree();
    for _ in 0..5 {
        h.key(KeyCode::Down);
    }
    let p = panel(&mut h);
    assert!(p.contains("status    ✗ orphaned · folder deleted"), "{p}");
    assert!(p.contains("branch    — (no repo)"), "{p}");
    assert!(p.contains("[a] clean up leftovers with aikill"), "{p}");
    insta::assert_snapshot!(h.screen());
    h.click_text("clean up leftovers");
    assert_eq!(h.app.modal(), Some(aigrep::app::Modal::Orphan));
    h.key(KeyCode::Esc);
    h.key(KeyCode::Char('a'));
    assert_eq!(h.app.modal(), Some(aigrep::app::Modal::Orphan));
}

#[test]
fn clicking_a_row_selects_it_and_a_second_click_folds_it() {
    let mut h = tree();
    h.click_text("▾ /tmp/demo");
    assert!(h.screen().contains("▌    ▾ /tmp/demo"));
    h.click_text("▾ /tmp/demo");
    let screen = h.screen();
    assert!(screen.contains("▌    ▸ /tmp/demo"), "{screen}");
    assert!(!screen.contains("11111111  ⎇ main"), "{screen}");
}

#[test]
fn the_status_bar_projects_stat_opens_the_tree() {
    let mut h = Harness::new();
    h.search("rate limit");
    h.click_text("◫ 2 projects");
    assert_eq!(h.app.screen(), Screen::Tree);
}

#[test]
fn narrow_terminals_drop_the_right_column() {
    let mut h = Harness::sized(Default::default(), 80, 24);
    h.search("rate limit");
    h.key(KeyCode::Char('3'));
    let screen = h.screen();
    assert!(!screen.contains("Project"), "{screen}");
    insta::assert_snapshot!(screen);
}

#[test]
fn ctrl_s_saves_the_query_to_the_config_and_lists_it() {
    let mut h = tree();
    h.ctrl('s');
    assert_eq!(h.app.toast().unwrap().text, "saved search · rate limit");
    let saved = aigrep::config::Config::load(&aigrep::config::path_in(h.aigrep_home.path())).saved;
    assert_eq!(saved.len(), 1);
    assert_eq!(
        (saved[0].query.as_str(), saved[0].mode.as_str()),
        ("rate limit", "literal")
    );
    assert!(panel(&mut h).contains("★ rate limit"), "{}", panel(&mut h));
    h.ctrl('s');
    assert_eq!(h.app.toast().unwrap().text, "already saved · rate limit");
    // and on the Start screen
    h.key(KeyCode::Char('/'));
    h.ctrl('u');
    h.key(KeyCode::Esc);
    assert_eq!(h.app.screen(), Screen::Start);
    let saved_col = h
        .screen()
        .lines()
        .find(|l| l.contains("★"))
        .unwrap_or_default()
        .to_string();
    assert!(saved_col.contains("rate limit"), "{}", h.screen());
}

#[test]
fn ctrl_s_with_no_query_says_so() {
    let mut h = Harness::new();
    h.ctrl('s');
    assert_eq!(
        h.app.toast().unwrap().text,
        "nothing to save · type a query first"
    );
    assert!(h.app.config().saved.is_empty());
}

#[test]
fn searches_are_kept_as_recent_newest_first_once_each() {
    let mut h = Harness::new();
    h.search("rate limit");
    h.key(KeyCode::Char('/'));
    h.ctrl('u');
    h.chars("retry");
    h.key(KeyCode::Enter);
    h.key(KeyCode::Char('/'));
    h.ctrl('u');
    h.chars("rate limit");
    h.key(KeyCode::Enter);
    let recent: Vec<_> = h
        .app
        .config()
        .recent
        .iter()
        .map(|s| s.query.as_str())
        .collect();
    assert_eq!(recent, ["rate limit", "retry"]);
    let on_disk =
        aigrep::config::Config::load(&aigrep::config::path_in(h.aigrep_home.path())).recent;
    assert_eq!(on_disk.len(), 2);
    assert_eq!(on_disk[0].at.as_deref(), Some("2026-12-10T12:00:00+00:00"));
    h.key(KeyCode::Char('3'));
    insta::assert_snapshot!(panel(&mut h));
}

#[test]
fn clicking_a_saved_or_recent_search_loads_it() {
    let cfg = aigrep::config::Config {
        saved: vec![aigrep::config::StoredSearch {
            query: "retry".into(),
            mode: "fuzzy".into(),
            at: None,
        }],
        ..Default::default()
    };
    let mut h = Harness::with_config(cfg);
    h.search("rate limit");
    h.key(KeyCode::Char('3'));
    h.click_text("★ retry");
    assert_eq!(h.app.query(), "retry");
    assert_eq!(h.app.mode().name(), "fuzzy");
    assert_eq!(h.app.screen(), Screen::Tree);
    assert_eq!(h.app.toast().unwrap().text, "loaded search · retry");
    h.click_text("◷ rate limit");
    assert_eq!(h.app.query(), "rate limit");
    assert_eq!(h.app.mode().name(), "literal");
}
