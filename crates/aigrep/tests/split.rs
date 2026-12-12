//! Seam 2: layout 2, Split (facets · hits · live transcript), drawn at 132×40.

mod common;

use aigrep::app::{Screen, SplitFocus};
use common::Harness;
use ratatui::crossterm::event::KeyCode;

/// "rate limit" in the Split layout.
fn split() -> Harness {
    let mut h = Harness::new();
    h.search("rate limit");
    h.key(KeyCode::Char('2'));
    h
}

#[test]
fn two_opens_three_panes() {
    let mut h = split();
    assert_eq!(h.app.screen(), Screen::Split);
    let screen = h.screen();
    assert!(screen.contains("2/4  Split"));
    assert!(screen.contains("Facets"));
    assert!(screen.contains("Hits · 5"));
    assert!(screen.contains("Transcript · live"));
    insta::assert_snapshot!(screen);
}

/// The colour of the top-left corner of the pane titled `title`.
fn border(h: &mut Harness, title: &str) -> ratatui::style::Color {
    let (x, y) = h.find(&format!("─┤ {title}")).unwrap();
    h.draw()[(x - 1, y)].fg
}

#[test]
fn f_and_arrows_move_focus_and_the_focused_pane_gets_the_accent_border() {
    let mut h = split();
    let p = h.app.palette();
    assert_eq!(border(&mut h, "Hits"), p.accent);
    assert_eq!(border(&mut h, "Facets"), p.border);

    h.key(KeyCode::Char('f'));
    assert_eq!(h.app.split().focus, SplitFocus::Facets);
    assert_eq!(border(&mut h, "Facets"), p.accent);
    assert_eq!(border(&mut h, "Hits"), p.border);
    assert!(h.screen().contains("space toggle"));

    h.key(KeyCode::Right);
    assert_eq!(h.app.split().focus, SplitFocus::Hits);
    h.key(KeyCode::Left);
    assert_eq!(h.app.split().focus, SplitFocus::Facets);
    h.key(KeyCode::Char('f'));
    assert_eq!(h.app.split().focus, SplitFocus::Hits);
}

#[test]
fn toggling_a_checkbox_rewrites_the_query_and_reruns_it() {
    let mut h = split();
    h.key(KeyCode::Char('f'));
    // harness cla, then role user
    h.key(KeyCode::Down);
    h.key(KeyCode::Char(' '));
    assert_eq!(h.app.query(), "rate limit role:user");
    let screen = h.screen();
    assert!(screen.contains("Hits · 3"), "{screen}");
    assert!(screen.contains("[✓] ▸  user             3"), "{screen}");
    // counts of the role section ignore the role facet itself
    assert!(screen.contains("[ ] ◇  agent            2"), "{screen}");

    h.key(KeyCode::Enter);
    assert_eq!(h.app.query(), "rate limit");
    assert!(h.screen().contains("Hits · 5"));
}

#[test]
fn a_date_radio_replaces_the_after_facet() {
    let mut h = Harness::new();
    h.search("rate limit after:30d");
    h.key(KeyCode::Char('2'));
    assert!(h.screen().contains("Hits · 0"));
    assert!(h.screen().contains("(•) last 30 days        0"));
    h.click_text("( ) last 90 days");
    assert_eq!(h.app.query(), "rate limit after:90d");
    assert_eq!(h.app.split().focus, SplitFocus::Facets);
    let screen = h.screen();
    assert!(screen.contains("Hits · 5"), "{screen}");
    assert!(screen.contains("(•) last 90 days        5"), "{screen}");
    h.click_text("(•) last 90 days");
    assert_eq!(h.app.query(), "rate limit");
}

#[test]
fn moving_through_hits_updates_the_live_transcript() {
    let mut h = split();
    h.key(KeyCode::Down);
    assert!(h.screen().contains("│▌◇  claude  14:05 ◆ hit"));
    h.key(KeyCode::Char('n'));
    h.key(KeyCode::Char('n'));
    let screen = h.screen();
    assert!(screen.contains("⎇ worktree-agent-a1"), "{screen}");
    h.click_text("/compact keep rate limit notes");
    assert!(h.screen().contains("⎇ main"));
    assert_eq!(h.app.split().sel, 2);
}

#[test]
fn v_reads_the_selected_hit_and_esc_comes_back_to_split() {
    let mut h = split();
    h.key(KeyCode::Down);
    h.key(KeyCode::Char('v'));
    assert_eq!(h.app.screen(), Screen::Reader);
    assert!(h.screen().contains("hit 2/3"));
    h.key(KeyCode::Esc);
    assert_eq!(h.app.screen(), Screen::Split);
}

#[test]
fn f_on_results_jumps_to_split_with_the_facets_focused() {
    let mut h = Harness::new();
    h.search("rate limit");
    h.key(KeyCode::Char('f'));
    assert_eq!(h.app.screen(), Screen::Split);
    assert_eq!(h.app.split().focus, SplitFocus::Facets);
    h.key(KeyCode::Esc);
    assert_eq!(h.app.split().focus, SplitFocus::Hits);
}

#[test]
fn degrades_at_80_by_24() {
    let mut h = Harness::sized(aigrep::config::Config::default(), 80, 24);
    h.search("rate limit");
    h.key(KeyCode::Char('2'));
    insta::assert_snapshot!(h.screen());
}

#[test]
fn the_facet_sidebar_scrolls_to_the_selected_facet() {
    let mut h = Harness::sized(aigrep::config::Config::default(), 80, 24);
    h.search("rate limit");
    h.key(KeyCode::Char('f'));
    for _ in 0..8 {
        h.key(KeyCode::Down);
    }
    let screen = h.screen();
    assert!(
        screen.contains("│▌ ( ) last 30 days        0 │"),
        "{screen}"
    );
}

#[test]
fn a_facet_toggle_on_an_empty_query_lists_sessions() {
    let mut h = split();
    h.key(KeyCode::Char('/'));
    h.ctrl('u');
    h.key(KeyCode::Down);
    assert_eq!(h.app.screen(), Screen::Split);
    h.key(KeyCode::Char('f'));
    // the first pick is the first harness
    h.key(KeyCode::Char(' '));
    assert!(h.app.query().starts_with("harness:"), "{}", h.app.query());
    let screen = h.screen();
    assert!(!screen.contains("no hits"), "{screen}");
    assert!(!h.app.split_hits().is_empty(), "{screen}");
    // the live transcript shows the selected session
    assert!(screen.contains("Transcript · live"), "{screen}");
}
