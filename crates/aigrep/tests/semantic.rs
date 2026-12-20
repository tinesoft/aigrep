//! Seam 2: semantic mode in the TUI, with the core's tiny test model. `tab` reaches it once
//! enabled, a semantic search runs on Enter or after a pause, and the query bar, Start box,
//! status bar, Index block and Settings show the model and Semantic coverage as designed.

mod common;

use std::time::Duration;

use aigrep::app::Outcome;
use aigrep::config::Config;
use aigrep_core::MatchMode;
use common::{config_text, selected_row, stable_screen, Harness, Semantic};
use ratatui::crossterm::event::KeyCode;

fn sessions(h: &Harness) -> Vec<String> {
    match h.app.outcome() {
        Outcome::Hits(r) => r
            .groups
            .iter()
            .flat_map(|g| &g.sessions)
            .map(|s| s.session.key.harness.code().to_string())
            .collect(),
        _ => vec![],
    }
}

/// The screen with session ids masked: Aider's depend on where the test copied its files.
fn masked(h: &mut Harness) -> String {
    let id = regex::Regex::new(r"\b[0-9a-f]{8}\b").unwrap();
    id.replace_all(&h.screen(), "▒▒▒▒▒▒▒▒").into_owned()
}

fn semantic_mode(c: &mut Config) {
    c.search.mode = MatchMode::Semantic;
}

fn config(edit: impl FnOnce(&mut Config)) -> Config {
    let mut c = Config::default();
    edit(&mut c);
    c
}

#[test]
fn tab_cycles_literal_regex_fuzzy_semantic_once_enabled() {
    let mut h = Harness::semantic(Semantic::Covered);
    h.search("rate limit");
    let mut seen = vec![];
    for _ in 0..4 {
        h.key(KeyCode::Tab);
        seen.push(h.app.mode().name());
    }
    assert_eq!(seen, ["regex", "fuzzy", "semantic", "literal"]);
    h.click_text(" semantic ");
    assert_eq!(h.app.mode(), MatchMode::Semantic);
    assert!(h.app.toast().is_none(), "no 'semantic is off' toast");
}

#[test]
fn a_semantic_search_runs_on_enter_not_on_every_keystroke() {
    let mut h = Harness::semantic_config(Semantic::Covered, config(semantic_mode));
    h.search("rate limit");
    assert_eq!(h.app.mode(), MatchMode::Semantic);
    assert!(sessions(&h).contains(&"cla".to_string()));

    h.key(KeyCode::Char('/'));
    h.chars(" harness:cdx");
    assert!(
        sessions(&h).contains(&"cla".to_string()),
        "typing alone doesn't search"
    );
    h.key(KeyCode::Enter);
    assert!(!sessions(&h).is_empty());
    assert!(
        sessions(&h).iter().all(|s| s == "cdx"),
        "{:?}",
        sessions(&h)
    );
}

#[test]
fn a_semantic_search_runs_300_ms_after_the_last_keystroke() {
    let mut h = Harness::semantic_config(Semantic::Covered, config(semantic_mode));
    h.search("rate limit");
    h.key(KeyCode::Char('/'));
    h.chars(" harness:cdx");
    h.app.tick();
    assert!(sessions(&h).contains(&"cla".to_string()), "not yet");
    std::thread::sleep(Duration::from_millis(320));
    h.app.tick();
    assert!(
        sessions(&h).iter().all(|s| s == "cdx"),
        "{:?}",
        sessions(&h)
    );
}

#[test]
fn other_modes_still_search_as_you_type() {
    let mut h = Harness::semantic(Semantic::Covered);
    h.search("rate limit");
    h.key(KeyCode::Char('/'));
    h.chars(" harness:cdx");
    assert!(sessions(&h).iter().all(|s| s == "cdx"));
}

#[test]
fn a_saved_semantic_mode_starts_in_literal_while_semantic_is_off_and_stays_in_the_file() {
    let mut h = Harness::with_config(config(semantic_mode));
    assert_eq!(h.app.mode(), MatchMode::Literal);
    h.search("rate limit");
    h.key(KeyCode::Char('t'));
    assert!(config_text(&h).contains("mode = \"semantic\""));

    let h = Harness::semantic_config(Semantic::Covered, config(semantic_mode));
    assert_eq!(h.app.mode(), MatchMode::Semantic);
}

#[test]
fn settings_offer_semantic_as_the_match_mode_once_enabled() {
    let mut h = Harness::semantic(Semantic::Covered);
    h.key(KeyCode::Esc);
    h.key(KeyCode::Char('s'));
    for _ in 0..40 {
        if selected_row(&mut h).contains("match mode") {
            break;
        }
        h.key(KeyCode::Down);
    }
    for _ in 0..3 {
        h.key(KeyCode::Right);
    }
    assert!(selected_row(&mut h).contains("◂ semantic ▸"));
    assert!(config_text(&h).contains("mode = \"semantic\""));
    h.key(KeyCode::Right);
    assert!(selected_row(&mut h).contains("◂ literal ▸"));
}

#[test]
fn at_most_200_hits_by_meaning_read_as_a_bound() {
    let mut h = Harness::semantic_with_sessions(220);
    h.key(KeyCode::Tab);
    h.key(KeyCode::Tab);
    h.key(KeyCode::Tab);
    h.search("zzqx");
    assert!(h.screen().contains("≤200 hits"), "{}", h.screen());
}

#[test]
fn semantic_results_screen() {
    let mut h = Harness::semantic_config(Semantic::Covered, config(semantic_mode));
    h.search("throttle requests per key");
    h.key(KeyCode::Char('/'));
    insta::assert_snapshot!(masked(&mut h));
}

#[test]
fn semantic_results_while_catching_up_are_partial() {
    let mut h = Harness::semantic_config(Semantic::CatchingUp, config(semantic_mode));
    h.search("throttle requests per key");
    let screen = masked(&mut h);
    assert!(screen.contains("hits · partial"));
    insta::assert_snapshot!(screen);
}

#[test]
fn start_screen_with_semantic_on() {
    let mut h = Harness::semantic(Semantic::Covered);
    insta::assert_snapshot!(h.screen());
}

#[test]
fn start_screen_while_semantic_catches_up() {
    let mut h = Harness::semantic(Semantic::CatchingUp);
    insta::assert_snapshot!(h.screen());
}

#[test]
fn settings_show_the_semantic_search_row() {
    let mut h = Harness::semantic(Semantic::CatchingUp);
    h.key(KeyCode::Esc);
    h.key(KeyCode::Char('s'));
    for _ in 0..40 {
        if selected_row(&mut h).contains("semantic search") {
            break;
        }
        h.key(KeyCode::Down);
    }
    insta::assert_snapshot!(stable_screen(&mut h));
}

#[test]
fn the_watcher_embeds_new_messages_and_coverage_follows() {
    let mut h = Harness::live_semantic();
    assert!(
        h.tick_until(20, |h| h.screen().contains("semantic · tiny-test ")),
        "never fully covered:\n{}",
        h.screen()
    );
    let before = h.app.semantic().unwrap().total;
    common::add_claude_session(h.home.path(), 7, "/tmp/late", "written while aigrep ran");
    assert!(
        h.tick_until(20, |h| h.app.semantic().is_some_and(|s| (
            s.embedded, s.total
        ) == (
            before + 1,
            before + 1
        ))),
        "{:?}",
        h.app.semantic()
    );
}
