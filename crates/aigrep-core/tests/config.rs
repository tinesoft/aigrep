//! `config.toml` stays a file the user can edit by hand (spec US91): saving changes only the
//! values aigrep owns.

use std::fs;

use aigrep_core::config::{Config, StoredSearch, ThemeMode};
use aigrep_core::MatchMode;

#[test]
fn saving_keeps_the_users_comments_and_layout() {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("config.toml");
    let hand_written = "\
# where my repos live
project_roots = [\"~/code\"]  # just the one

[ui]
# I like it dark at night
theme = \"dark\"
accent = \"teal\"  # the default, written down
";
    fs::write(&path, hand_written).unwrap();

    let mut cfg = Config::load(&path);
    cfg.ui.theme = ThemeMode::Light;
    cfg.save(&path).unwrap();

    let expected = hand_written.replace("theme = \"dark\"", "theme = \"light\"");
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);
}

#[test]
fn saving_over_a_broken_file_fails_and_leaves_it_alone() {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("config.toml");
    let half_edited = "project_roots = [\"~/code\"\n\n[ui]\ntheme = \"dark\"\n";
    fs::write(&path, half_edited).unwrap();

    let mut cfg = Config::load(&path);
    cfg.ui.theme = ThemeMode::Light;
    let err = cfg.save(&path).unwrap_err();

    assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);
    assert_eq!(fs::read_to_string(&path).unwrap(), half_edited);
}

#[test]
fn saving_over_a_file_with_a_mistyped_value_fails_and_leaves_it_alone() {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("config.toml");
    let mistyped = "project_roots = [\"~/code\"]\n\n[ui]\ntheme = 3\n";
    fs::write(&path, mistyped).unwrap();

    let mut cfg = Config::load(&path);
    cfg.ui.theme = ThemeMode::Light;
    let err = cfg.save(&path).unwrap_err();

    assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);
    assert_eq!(fs::read_to_string(&path).unwrap(), mistyped);
}

#[test]
fn recording_a_search_keeps_the_comments_on_saved_searches() {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("config.toml");
    let hand_written = "\
# the ones I keep coming back to
[[saved]]
query = \"flaky test after:7d\"  # CI again
mode = \"literal\"
";
    fs::write(&path, hand_written).unwrap();

    let mut cfg = Config::load(&path);
    cfg.recent.push(StoredSearch {
        query: "rate limit".into(),
        mode: MatchMode::Literal,
        at: Some("2026-12-10T12:00:00+00:00".into()),
    });
    cfg.save(&path).unwrap();

    let text = fs::read_to_string(&path).unwrap();
    assert!(text.starts_with(hand_written), "{text}");
    assert_eq!(Config::load(&path).recent.len(), 1);
}
