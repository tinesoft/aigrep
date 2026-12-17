//! Seam 2: the Settings screen's Privacy section (redact, allow R to reveal, remember searches).

mod common;

use aigrep::app::{Modal, Screen, ToastKind};
use aigrep::config::{Config, StoredSearch};
use aigrep_core::MatchMode;
use common::{config_text, selected_row, stable_screen, Harness};
use ratatui::crossterm::event::KeyCode;

/// A fake secret planted in `fixtures/secrets` (random; not a real credential).
const PLANTED: &str = "ghp_eJGSSuZoaI0pNbmzNeN6vtVu8JfWJ7pq3wET";

/// Opens Settings and selects the row labelled `label`.
fn select(h: &mut Harness, label: &str) {
    if h.app.screen() != Screen::Settings {
        h.shortcut('s');
    }
    for _ in 0..40 {
        h.key(KeyCode::Up);
    }
    for _ in 0..40 {
        if selected_row(h).contains(label) {
            return;
        }
        h.key(KeyCode::Down);
    }
    panic!("no row {label}:\n{}", h.screen());
}

/// Turns redaction off from Settings, confirming in the modal.
fn redaction_off(h: &mut Harness) {
    select(h, "redact secrets in previews");
    h.key(KeyCode::Right);
    assert_eq!(h.app.modal(), Some(Modal::Reveal));
    h.key(KeyCode::Enter);
}

#[test]
fn the_rows_write_redact_allow_reveal_and_history() {
    let mut h = Harness::new();
    // Redaction first: with reveal off it can't be turned off.
    redaction_off(&mut h);
    assert!(selected_row(&mut h).contains("[ ] off"));
    select(&mut h, "allow R to reveal");
    assert!(selected_row(&mut h).contains("[✓] on"));
    h.key(KeyCode::Right);
    assert!(selected_row(&mut h).contains("[ ] off"));
    select(&mut h, "remember searches");
    h.key(KeyCode::Right);
    let text = config_text(&h);
    for line in [
        "[privacy]\n",
        "\nredact = false\n",
        "\nallow_reveal = false\n",
        "\nhistory = false\n",
    ] {
        assert!(text.contains(line), "{line}: {text}");
    }

    // Turning them back on writes nothing (defaults aren't stored), redaction without asking.
    select(&mut h, "redact secrets in previews");
    h.key(KeyCode::Right);
    assert_eq!(h.app.modal(), None);
    select(&mut h, "allow R to reveal");
    h.key(KeyCode::Left);
    select(&mut h, "remember searches");
    h.key(KeyCode::Left);
    assert!(
        !config_text(&h).contains("[privacy]"),
        "{}",
        config_text(&h)
    );
}

#[test]
fn turning_redaction_off_asks_first_and_cancelling_keeps_it_on() {
    let mut h = Harness::with_secrets(&[]);
    select(&mut h, "redact secrets in previews");
    h.key(KeyCode::Right);
    assert_eq!(h.app.modal(), Some(Modal::Reveal));
    let screen = h.screen();
    assert!(screen.contains("Reveal redacted secret?"), "{screen}");
    assert!(
        screen.contains("the Reader will show every secret in clear text"),
        "{screen}"
    );
    h.key(KeyCode::Esc);
    assert_eq!(h.app.modal(), None);
    assert!(selected_row(&mut h).contains("[✓] on"));
    assert!(!config_text(&h).contains("redact"));
    assert!(h.screen().contains("redaction on"));
}

#[test]
fn with_redaction_off_the_reader_shows_secrets_and_previews_stay_redacted() {
    let mut h = Harness::with_secrets(&[]);
    redaction_off(&mut h);
    assert_eq!(
        h.app.toast().map(|t| (t.text.as_str(), t.kind)),
        Some(("redaction off · the Reader shows secrets", ToastKind::Warn))
    );
    // The row is drawn in the warning colour, and the status bar says so.
    let screen = stable_screen(&mut h);
    insta::assert_snapshot!(screen);
    let (x, y) = h.find("◂ [ ] off").expect("the redact row");
    let x = x + 2;
    let warn =
        aigrep::theme::Palette::new(h.app.config().ui.theme, h.app.config().ui.accent, true).warn;
    assert_eq!(h.draw()[(x, y)].fg, warn);
    assert!(screen.contains("redaction off"), "{screen}");

    h.key(KeyCode::Esc);
    h.search("planted token");
    let screen = h.screen();
    assert!(!screen.contains(PLANTED), "{screen}");
    assert!(screen.contains("redaction off"), "{screen}");
    h.key(KeyCode::Char('v'));
    assert_eq!(h.app.screen(), Screen::Reader);
    let screen = h.screen();
    assert!(screen.contains(PLANTED), "{screen}");
    assert!(screen.contains("redaction off"), "{screen}");
}

#[test]
fn redaction_off_shows_on_every_screen_after_a_restart() {
    let mut config = Config::default();
    config.privacy.redact = false;
    let mut h = Harness::with_config(config);
    assert!(h.screen().contains("redaction off"));
    h.search("rate limit");
    for key in ['1', '2', '3', '4', 'S', 's'] {
        h.key(KeyCode::Char(key));
        let screen = h.screen();
        assert!(screen.contains("redaction off"), "{key}: {screen}");
    }
}

#[test]
fn with_reveal_off_r_reveals_nothing_and_says_why() {
    let mut h = Harness::with_secrets(&[]);
    select(&mut h, "allow R to reveal");
    h.key(KeyCode::Right);
    h.key(KeyCode::Esc);
    h.search("planted token");
    for screen in [Screen::Results, Screen::Reader] {
        if screen == Screen::Reader {
            h.key(KeyCode::Char('v'));
        }
        h.key(KeyCode::Char('R'));
        assert_eq!(h.app.modal(), None);
        assert!(!h.app.revealed());
        assert_eq!(
            h.app.toast().map(|t| (t.text.as_str(), t.kind)),
            Some(("reveal is off in Settings", ToastKind::Info))
        );
        assert!(!h.screen().contains(PLANTED));
    }
}

#[test]
fn with_reveal_off_redaction_cannot_be_turned_off() {
    let mut h = Harness::with_secrets(&[]);
    select(&mut h, "allow R to reveal");
    h.key(KeyCode::Right);
    let before = config_text(&h);
    select(&mut h, "redact secrets in previews");
    h.key(KeyCode::Right);
    assert_eq!(h.app.modal(), None);
    assert_eq!(
        h.app.toast().map(|t| (t.text.as_str(), t.kind)),
        Some(("reveal is off in Settings", ToastKind::Info))
    );
    assert!(selected_row(&mut h).contains("[✓] on"));
    assert_eq!(config_text(&h), before);
}

#[test]
fn with_reveal_off_the_reader_keeps_secrets_hidden_even_with_redaction_off_in_the_file() {
    let mut config = Config::default();
    config.privacy.redact = false;
    config.privacy.allow_reveal = false;
    let mut h = Harness::with_secrets_config(config);
    h.search("planted token");
    h.key(KeyCode::Char('v'));
    assert_eq!(h.app.screen(), Screen::Reader);
    let screen = h.screen();
    assert!(!screen.contains(PLANTED), "{screen}");
    assert!(!screen.contains("redaction off"), "{screen}");
}

#[test]
fn with_history_off_searches_are_not_remembered_and_start_shows_no_recent_list() {
    let mut config = Config::default();
    config.recent.push(StoredSearch {
        query: "old query".into(),
        mode: MatchMode::Literal,
        at: Some("2026-12-09T12:00:00Z".into()),
    });
    let mut h = Harness::with_config(config);
    assert!(h.screen().contains("old query"));
    select(&mut h, "remember searches");
    h.key(KeyCode::Right);
    h.key(KeyCode::Esc);
    assert_eq!(h.app.screen(), Screen::Start);
    let screen = h.screen();
    assert!(!screen.contains("▍ recent"), "{screen}");
    assert!(!screen.contains("old query"), "{screen}");
    assert!(screen.contains("▍ saved"), "{screen}");

    h.search("rate limit");
    let text = config_text(&h);
    assert!(!text.contains("rate limit"), "{text}");
    // The stored history is kept as it was.
    assert!(text.contains("old query"), "{text}");

    // Saved searches still work.
    h.ctrl('s');
    let text = config_text(&h);
    assert!(text.contains("[[saved]]\nquery = \"rate limit\""), "{text}");
    h.key(KeyCode::Char('H'));
    let screen = h.screen();
    assert!(screen.contains("rate limit"), "{screen}");
    assert!(!screen.contains("old query"), "{screen}");
}

#[test]
fn with_history_off_browsing_uses_the_default_query_and_the_tree_lists_no_recent() {
    let mut config = Config::default();
    config.privacy.history = false;
    config.recent.push(StoredSearch {
        query: "old query".into(),
        mode: MatchMode::Literal,
        at: Some("2026-12-09T12:00:00Z".into()),
    });
    config.saved.push(StoredSearch {
        query: "kept search".into(),
        mode: MatchMode::Literal,
        at: None,
    });
    let mut h = Harness::with_config(config.clone());
    // enter on an empty Start query
    h.key(KeyCode::Enter);
    assert_eq!(h.app.query(), aigrep::app::DEFAULT_QUERY);

    // a layout key with an empty query
    let mut h = Harness::with_config(config);
    h.key(KeyCode::Esc); // leave typing: single keys act
    h.key(KeyCode::Char('3'));
    assert_eq!(h.app.query(), aigrep::app::DEFAULT_QUERY);
    let screen = h.screen();
    assert!(!screen.contains("old query"), "{screen}");
    assert!(!screen.contains("▍ recent"), "{screen}");
    assert!(screen.contains("kept search"), "{screen}");
}
