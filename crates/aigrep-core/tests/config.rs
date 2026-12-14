//! `config.toml` stays a file the user can edit by hand (spec US91): saving changes only the
//! values aigrep owns.

use std::fs;

use aigrep_core::config::{Accent, Config, StoredSearch, ThemeMode};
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
fn saving_after_one_bad_value_keeps_the_users_comments_and_unknown_keys() {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("config.toml");
    let one_typo = "\
# where my repos live
project_roots = [\"~/code\"]
future = 3  # a key from a newer aig

[ui]
theme = 3  # oops
accent = \"teal\"
density = \"compact\"
";
    fs::write(&path, one_typo).unwrap();

    let mut cfg = Config::load(&path);
    cfg.ui.accent = Accent::Indigo;
    cfg.save(&path).unwrap();

    let expected = one_typo.replace("accent = \"teal\"", "accent = \"indigo\"");
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);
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

#[test]
fn one_bad_value_falls_back_to_its_default_and_the_rest_still_loads() {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("config.toml");
    let one_typo = "\
project_roots = [\"~/code\"]
editor = \"zed\"

[ui]
theme = \"purple\"
accent = \"amber\"

[[saved]]
query = \"flaky test\"
mode = \"regex\"

[[saved]]
mode = \"literal\"
";
    fs::write(&path, one_typo).unwrap();

    let cfg = Config::load(&path);

    assert_eq!(cfg.ui.theme, ThemeMode::Dark);
    assert_eq!(cfg.ui.accent, Accent::Amber);
    assert_eq!(cfg.editor.as_deref(), Some("zed"));
    assert_eq!(cfg.project_roots, Some(vec!["~/code".to_string()]));
    assert_eq!(cfg.saved.len(), 1);
}

#[test]
fn a_setting_left_at_its_default_is_not_written() {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("config.toml");

    let mut cfg = Config::default();
    cfg.ui.theme = ThemeMode::Light;
    cfg.save(&path).unwrap();
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "[ui]\ntheme = \"light\"\n"
    );

    cfg.ui.theme = ThemeMode::Dark;
    cfg.save(&path).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "");
}

#[test]
fn a_file_that_is_not_toml_reads_as_the_defaults() {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("config.toml");
    fs::write(&path, "editor = \"zed\"\n[ui\ntheme = \"light\"\n").unwrap();

    assert_eq!(Config::load(&path), Config::default());
}

#[test]
fn changing_a_bad_value_writes_over_it() {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("config.toml");
    fs::write(&path, "[ui]\ntheme = \"purple\"  # hmm\n").unwrap();

    let mut cfg = Config::load(&path);
    cfg.ui.theme = ThemeMode::Light;
    cfg.save(&path).unwrap();

    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "[ui]\ntheme = \"light\"  # hmm\n"
    );
}
