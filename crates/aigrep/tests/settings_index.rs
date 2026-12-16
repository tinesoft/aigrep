//! Seam 2: the Settings screen's Index section (watch, subagents, location, harness sources).

mod common;

use std::fs;
use std::path::Path;

use aigrep::app::{Screen, ToastKind};
use common::{config_text, selected_row, Harness};
use ratatui::crossterm::event::KeyCode;

/// Opens Settings and moves down to the row labelled `label`.
fn select(h: &mut Harness, label: &str) {
    if h.app.screen() != Screen::Settings {
        h.key(KeyCode::Char('s'));
    }
    for _ in 0..40 {
        if selected_row(h).contains(label) {
            return;
        }
        h.key(KeyCode::Down);
    }
    panic!("no row {label}:\n{}", h.screen());
}

/// Writes a Claude Code session saying "`word` appeared while aigrep ran".
fn add_session(home: &Path, word: &str) {
    let dir = home.join(".claude/projects/-tmp-live");
    fs::create_dir_all(&dir).unwrap();
    let id = "99999999-9999-4999-8999-999999999999";
    let line = format!(
        concat!(
            r#"{{"type":"user","cwd":"/tmp/live","sessionId":"{id}","gitBranch":"main","#,
            r#""timestamp":"2026-12-01T10:00:00.000Z","uuid":"u-live","#,
            r#""message":{{"role":"user","content":"{word} appeared while aigrep ran"}}}}"#
        ),
        id = id,
        word = word,
    );
    fs::write(dir.join(format!("{id}.jsonl")), line + "\n").unwrap();
}

#[test]
fn the_index_rows_show_their_values_and_write_index_watch_and_subagents() {
    let mut h = Harness::new();
    select(&mut h, "watch stores live");
    assert!(selected_row(&mut h).contains("◂ [✓] on ▸"));
    h.key(KeyCode::Enter);
    assert!(selected_row(&mut h).contains("◂ [ ] off ▸"));
    select(&mut h, "include subagent sessions");
    h.key(KeyCode::Right);
    assert!(selected_row(&mut h).contains("◂ [ ] off ▸"));
    assert_eq!(
        config_text(&h).trim_start(),
        "[index]\nwatch = false\nsubagents = false\n"
    );
    // Back on: the defaults aren't written.
    h.key(KeyCode::Left);
    select(&mut h, "harness sources");
    assert!(selected_row(&mut h).contains("◂ open  S ▸"));
    assert_eq!(config_text(&h).trim_start(), "[index]\nwatch = false\n");
}

#[test]
fn turning_watch_off_stops_live_updates_at_once_and_on_starts_them_again() {
    let mut h = Harness::live();
    assert!(h.tick_until(10, |h| h.app.screen() == Screen::Splash));
    h.key(KeyCode::Esc);
    h.search("rate limit");
    assert!(h.tick_until(10, |h| h.screen().contains("watching")));

    select(&mut h, "watch stores live");
    h.key(KeyCode::Enter);
    h.key(KeyCode::Esc);
    assert!(
        h.screen().contains("off · rescan on start"),
        "the Index block still says watching:\n{}",
        h.screen()
    );

    h.key(KeyCode::Char('/'));
    for _ in 0.."rate limit".len() {
        h.key(KeyCode::Backspace);
    }
    h.search("wallabyte");
    add_session(h.home.path(), "wallabyte");
    assert!(
        !h.tick_until(2, |h| h.screen().contains("wallabyte appeared")),
        "indexed while watch is off:\n{}",
        h.screen()
    );

    select(&mut h, "watch stores live");
    h.key(KeyCode::Enter);
    h.key(KeyCode::Esc);
    assert!(
        h.tick_until(10, |h| h.screen().contains("wallabyte appeared")),
        "watch back on never picked the session up:\n{}",
        h.screen()
    );
    assert!(!h.screen().contains("off · rescan on start"));
}

/// The ids of the sessions the App's results hold.
fn session_ids(h: &Harness) -> Vec<String> {
    h.app
        .outcome()
        .groups()
        .iter()
        .flat_map(|g| &g.sessions)
        .map(|s| s.session.key.id.clone())
        .collect()
}

#[test]
fn subagents_off_hides_subagent_sessions_from_results_and_on_brings_them_back() {
    let mut h = Harness::new();
    h.search("rate limit");
    let subagent = "agent-a1b2c3";
    let with = session_ids(&h);
    assert!(with.iter().any(|id| id == subagent), "{with:?}");

    select(&mut h, "include subagent sessions");
    h.key(KeyCode::Enter);
    h.key(KeyCode::Esc);
    let without = session_ids(&h);
    assert!(!without.iter().any(|id| id == subagent), "{without:?}");
    assert_eq!(without.len(), with.len() - 1);

    select(&mut h, "include subagent sessions");
    h.key(KeyCode::Enter);
    h.key(KeyCode::Esc);
    assert_eq!(session_ids(&h), with);
}

#[test]
fn with_aigrep_home_set_the_location_row_is_locked_and_says_why() {
    let mut h = Harness::new();
    select(&mut h, "index location");
    assert!(
        selected_row(&mut h).contains("◂ set by AIGREP_HOME ▸"),
        "{}",
        selected_row(&mut h)
    );
    h.key(KeyCode::Enter);
    assert!(selected_row(&mut h).contains("set by AIGREP_HOME"));
    let toast = h.app.toast().expect("a toast");
    assert_eq!(
        (toast.text.as_str(), toast.kind),
        ("AIGREP_HOME sets the index location", ToastKind::Info)
    );
    assert_eq!(config_text(&h).trim_start(), "");
}

#[test]
fn changing_the_location_saves_it_and_says_it_applies_at_the_next_launch() {
    // AIGREP_HOME left empty: the config is ~/.aigrep/config.toml, the index the data dir's.
    let mut h = Harness::with_vars(&[("AIGREP_HOME", "")]);
    select(&mut h, "index location");
    assert!(selected_row(&mut h).contains("◂ data dir ▸"));
    h.key(KeyCode::Right);
    assert!(selected_row(&mut h).contains("◂ cache dir ▸"));
    let toast = h.app.toast().expect("a toast");
    assert_eq!(
        (toast.text.as_str(), toast.kind),
        ("index moves at next launch", ToastKind::Info)
    );
    let config = h.home.path().join(".aigrep/config.toml");
    assert_eq!(
        fs::read_to_string(config).unwrap().trim_start(),
        "[index]\nlocation = \"cache\"\n"
    );
    // The index in use stays where it is.
    assert!(h.home.path().join(".local/share/aigrep/index.db").is_file());
    assert!(!h.home.path().join(".cache/aigrep").exists());
}

#[test]
fn stepping_back_to_the_location_in_use_does_not_claim_a_move() {
    let mut h = Harness::with_vars(&[("AIGREP_HOME", "")]);
    select(&mut h, "index location");
    h.key(KeyCode::Right);
    h.key(KeyCode::Left);
    assert!(selected_row(&mut h).contains("◂ data dir ▸"));
    assert_eq!(h.app.toast().map(|t| t.text.as_str()), None);
    assert_eq!(config_text(&h).trim_start(), "");
}

#[test]
fn stepping_harness_sources_opens_sources() {
    let mut h = Harness::new();
    h.search("rate limit");
    select(&mut h, "harness sources");
    h.key(KeyCode::Enter);
    assert_eq!(h.app.screen(), Screen::Sources);
}
