//! Seam 2: live indexing in the TUI (splash, index meter, results filling in, the watcher).

mod common;

use std::fs;
use std::path::Path;

use aigrep::app::Screen;
use aigrep_core::{
    HarnessId, IndexEvent, IndexProgress, IndexState, RescanSummary, StoreProgress, Trigger,
    Watching,
};
use common::Harness;
use ratatui::crossterm::event::KeyCode;

fn store(
    harness: HarnessId,
    label: &'static str,
    files: usize,
    done: usize,
    sessions: usize,
) -> StoreProgress {
    StoreProgress {
        harness,
        store: "cli",
        label,
        files,
        done,
        sessions,
    }
}

/// Mid-way through a first run: cla read, cdx being read, opc not started.
fn halfway() -> IndexProgress {
    IndexProgress {
        done: 5,
        total: 9,
        harness: HarnessId::Cdx,
        sessions: 4,
        stores: vec![
            store(HarnessId::Cla, "~/.claude/projects", 3, 3, 3),
            store(HarnessId::Cdx, "~/.codex/sessions", 4, 2, 1),
            store(HarnessId::Opc, "~/.local/share/opencode/storage", 2, 0, 0),
        ],
    }
}

fn first_run(h: &mut Harness) {
    h.app
        .index_event(IndexEvent::Watching(Watching::Live { roots: 3 }));
    h.app
        .index_event(IndexEvent::Started(Trigger::Open(IndexState::Created)));
    h.app.index_event(IndexEvent::Progress(halfway()));
}

#[test]
fn splash_on_first_run() {
    let mut h = Harness::new();
    first_run(&mut h);
    assert_eq!(h.app.screen(), Screen::Splash);
    insta::assert_snapshot!(h.screen());
}

#[test]
fn splash_when_the_index_format_changed() {
    let mut h = Harness::new();
    h.app
        .index_event(IndexEvent::Started(Trigger::Open(IndexState::Rebuilt)));
    h.app.index_event(IndexEvent::Progress(halfway()));
    insta::assert_snapshot!(h.screen());
}

#[test]
fn an_existing_index_opens_without_the_splash() {
    let mut h = Harness::new();
    h.app
        .index_event(IndexEvent::Started(Trigger::Open(IndexState::Existing)));
    assert_eq!(h.app.screen(), Screen::Start);
}

#[test]
fn esc_on_the_splash_starts_searching_now() {
    let mut h = Harness::new();
    first_run(&mut h);
    h.key(KeyCode::Esc);
    assert_eq!(h.app.screen(), Screen::Start);
}

#[test]
fn the_splash_moves_on_by_itself_when_indexing_completes() {
    let mut h = Harness::new();
    first_run(&mut h);
    h.app
        .index_event(IndexEvent::Finished(Ok(RescanSummary::default())));
    assert!(h.screen().contains("100%"));
    for _ in 0..10 {
        h.app.tick();
    }
    assert_eq!(h.app.screen(), Screen::Start);
}

#[test]
fn ctrl_r_replays_the_splash_and_returns_to_the_screen_it_left() {
    let mut h = Harness::new();
    h.search("rate limit");
    h.ctrl('r');
    assert_eq!(h.app.screen(), Screen::Splash);
    assert!(h.screen().contains("esc  start searching now"));
    h.click_text("start searching now");
    assert_eq!(h.app.screen(), Screen::Results);
}

#[test]
fn the_status_meter_follows_index_progress() {
    let mut h = Harness::new();
    h.search("rate limit");
    let status = |h: &mut Harness| h.row(common::H - 1);
    assert!(
        status(&mut h).contains("100% · just now"),
        "{}",
        status(&mut h)
    );
    h.app.index_event(IndexEvent::Started(Trigger::Changed));
    h.app.index_event(IndexEvent::Progress(halfway()));
    assert!(
        status(&mut h).contains("55% · just now"),
        "{}",
        status(&mut h)
    );
    assert_eq!(
        h.app.screen(),
        Screen::Results,
        "no splash for a watch rescan"
    );
}

#[test]
fn the_index_block_shows_how_the_stores_are_followed() {
    let mut h = Harness::new();
    h.search("rate limit");
    assert!(h.screen().contains("off · rescan on start"));
    h.app
        .index_event(IndexEvent::Watching(Watching::Live { roots: 3 }));
    assert!(h.screen().contains("⠋ 3 stores live"));
}

fn add_session(home: &Path) {
    let dir = home.join(".claude/projects/-tmp-live");
    fs::create_dir_all(&dir).unwrap();
    let id = "99999999-9999-4999-8999-999999999999";
    let line = format!(
        concat!(
            r#"{{"type":"user","cwd":"/tmp/live","sessionId":"{id}","gitBranch":"main","#,
            r#""timestamp":"2026-12-01T10:00:00.000Z","uuid":"u-live","#,
            r#""message":{{"role":"user","content":"zebracorn appeared while aigrep ran"}}}}"#
        ),
        id = id
    );
    fs::write(dir.join(format!("{id}.jsonl")), line + "\n").unwrap();
}

#[test]
fn a_first_run_shows_the_splash_then_results_fill_in_and_new_sessions_appear() {
    let mut h = Harness::live();
    assert!(
        h.tick_until(10, |h| h.app.screen() == Screen::Splash),
        "no splash on a first run"
    );
    assert!(
        h.tick_until(10, |h| h.app.screen() == Screen::Start),
        "the splash never moved on:\n{}",
        h.screen()
    );
    h.search("rate limit");
    assert!(h.tick_until(5, |h| h.screen().contains("hits")));

    h.key(KeyCode::Char('/'));
    for _ in 0.."rate limit".len() {
        h.key(KeyCode::Backspace);
    }
    h.chars("zebracorn");
    h.key(KeyCode::Enter);
    assert!(h.screen().contains("0 hits") || !h.screen().contains("zebracorn appeared"));

    add_session(h.home.path());
    assert!(
        h.tick_until(10, |h| h.screen().contains("zebracorn appeared")),
        "the new session never appeared:\n{}",
        h.screen()
    );
}

#[test]
fn reindexing_a_harness_in_sources_runs_on_the_background_indexer() {
    let mut h = Harness::live();
    assert!(h.tick_until(10, |h| h.app.screen() == Screen::Splash));
    h.key(KeyCode::Esc);
    h.search("rate limit");
    h.key(KeyCode::Char('S'));
    assert_eq!(h.app.watch(), aigrep::app::Watch::Live);
    h.key(KeyCode::Enter);
    assert!(
        h.tick_until(10, |h| h.app.toast().is_some()),
        "no toast:\n{}",
        h.screen()
    );
    assert_eq!(
        h.app.toast().unwrap().text,
        "Claude Code reindexed · 3 sessions"
    );
}
