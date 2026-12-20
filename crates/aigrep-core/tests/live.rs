//! Seam 1: live indexing. A background indexer owns the write connection, a reader sees its
//! commits, and a watcher (or polling) keeps the index in step while it runs.

mod common;

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use aigrep_core::{
    Aigrep, HarnessId, IndexEvent, IndexState, Indexer, LiveOptions, Query, Trigger, Watching,
};
use common::Fixture;

const NEW_ID: &str = "99999999-9999-4999-8999-999999999999";

/// Writes one Claude Code session mentioning `word` under a new project folder.
fn add_session(home: &Path, word: &str) {
    let dir = home.join(".claude/projects/-tmp-live");
    fs::create_dir_all(&dir).unwrap();
    let line = format!(
        concat!(
            r#"{{"type":"user","cwd":"/tmp/live","sessionId":"{id}","gitBranch":"main","#,
            r#""timestamp":"2026-12-01T10:00:00.000Z","uuid":"u-live","#,
            r#""message":{{"role":"user","content":"{w} appeared while aigrep ran"}}}}"#
        ),
        id = NEW_ID,
        w = word
    );
    fs::write(dir.join(format!("{NEW_ID}.jsonl")), line + "\n").unwrap();
}

fn hits(core: &Aigrep, word: &str) -> usize {
    core.search(&Query::literal(word)).unwrap().hit_count
}

/// Drains events until `done` holds or `secs` pass.
fn wait_for(
    ix: &Indexer,
    secs: u64,
    events: &mut Vec<IndexEvent>,
    mut done: impl FnMut(&[IndexEvent]) -> bool,
) -> bool {
    let deadline = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < deadline {
        while let Some(ev) = ix.try_recv() {
            events.push(ev);
        }
        if done(events) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

fn finished(events: &[IndexEvent]) -> usize {
    events
        .iter()
        .filter(|e| matches!(e, IndexEvent::Finished(_)))
        .count()
}

#[test]
fn opening_tells_a_new_index_from_an_existing_or_rebuilt_one() {
    let fx = Fixture::new("cla");
    assert_eq!(Aigrep::open(fx.env()).unwrap().state(), IndexState::Created);
    assert_eq!(
        Aigrep::open(fx.env()).unwrap().state(),
        IndexState::Existing
    );
    {
        let db = fx.aigrep_home.path().join("index.db");
        let conn = rusqlite::Connection::open(db).unwrap();
        conn.pragma_update(None, "user_version", 1).unwrap();
    }
    assert_eq!(Aigrep::open(fx.env()).unwrap().state(), IndexState::Rebuilt);
}

#[test]
fn progress_lists_every_store_found_with_its_files_and_sessions() {
    let fx = Fixture::new("cla");
    let mut core = Aigrep::open(fx.env()).unwrap();
    let mut events = vec![];
    core.rescan(&mut |p| events.push(p)).unwrap();

    let first = events.first().unwrap();
    assert_eq!(first.done, 0, "an event before the first file is read");
    assert_eq!(first.total, 3);
    let last = events.last().unwrap();
    assert_eq!(last.stores.len(), 1);
    let cla = &last.stores[0];
    assert_eq!(
        (cla.harness, cla.store, cla.label, cla.files, cla.done),
        (HarnessId::Cla, "cli", "~/.claude/projects", 3, 3)
    );
    assert_eq!(cla.sessions, 3);
    assert_eq!(last.sessions, 3);
}

#[test]
fn reindex_re_reads_every_store_file_but_rewrites_nothing_unchanged() {
    let fx = Fixture::new("cla");
    let mut core = Aigrep::open(fx.env()).unwrap();
    core.rescan(&mut |_| {}).unwrap();
    let again = core.reindex(&mut |_| {}).unwrap();
    assert_eq!((again.files_read, again.sessions_written), (3, 0));
}

#[test]
fn a_reader_sees_what_the_indexer_commits() {
    let fx = Fixture::new("cla");
    let core = Aigrep::open(fx.env()).unwrap();
    let reader = core.reader().unwrap();
    assert_eq!(hits(&reader, "rate limit"), 0);

    let ix = Indexer::spawn(core, LiveOptions::manual());
    let mut events = vec![];
    assert!(wait_for(&ix, 10, &mut events, |e| finished(e) == 1));
    assert_eq!(events[0], IndexEvent::Watching(Watching::Off));
    assert_eq!(
        events[1],
        IndexEvent::Started(Trigger::Open(IndexState::Created))
    );
    assert!(events
        .iter()
        .any(|e| matches!(e, IndexEvent::Progress(p) if p.done == p.total)));
    assert!(hits(&reader, "rate limit") > 0);
}

#[test]
fn a_session_written_while_the_watcher_runs_is_indexed() {
    let fx = Fixture::new("cla");
    let core = Aigrep::open(fx.env()).unwrap();
    let reader = core.reader().unwrap();
    let ix = Indexer::spawn(core, LiveOptions::default());
    let mut events = vec![];
    assert!(wait_for(&ix, 10, &mut events, |e| finished(e) == 1));
    assert!(events
        .iter()
        .any(|e| matches!(e, IndexEvent::Watching(Watching::Live { roots }) if *roots > 0)));

    add_session(fx.home.path(), "zebracorn");
    assert!(
        wait_for(&ix, 10, &mut events, |_| hits(&reader, "zebracorn") == 1),
        "the new session never showed up: {events:?}"
    );
    assert!(events
        .iter()
        .any(|e| matches!(e, IndexEvent::Started(Trigger::Changed))));
}

#[test]
fn a_harness_whose_store_appears_while_aigrep_runs_is_followed() {
    // No Claude Code store at all when the indexer starts.
    let fx = Fixture::new("cdx");
    let core = Aigrep::open(fx.env()).unwrap();
    let reader = core.reader().unwrap();
    let ix = Indexer::spawn(
        core,
        LiveOptions {
            discover: Some(Duration::from_millis(200)),
            ..LiveOptions::default()
        },
    );
    let mut events = vec![];
    assert!(wait_for(&ix, 10, &mut events, |e| finished(e) == 1));
    let watched = live_roots(&events).expect("watching");

    add_session(fx.home.path(), "wombatcake");
    assert!(
        wait_for(&ix, 10, &mut events, |_| hits(&reader, "wombatcake") == 1),
        "the first session never showed up: {events:?}"
    );
    // Its folder is watched from then on. The indexer starts watching it just after the
    // rescan that found it: a file written before then would go unnoticed.
    assert!(
        wait_for(&ix, 10, &mut events, |e| live_roots(e) > Some(watched)),
        "the new folder was never watched: {events:?}"
    );
    let more = fx
        .home
        .path()
        .join(".claude/projects/-tmp-live/88888888-8888-4888-8888-888888888888.jsonl");
    fs::write(
        &more,
        concat!(
            r#"{"type":"user","cwd":"/tmp/live","sessionId":"88888888-8888-4888-8888-888888888888","#,
            r#""timestamp":"2026-12-01T11:00:00.000Z","uuid":"u-more","#,
            r#""message":{"role":"user","content":"platypie too"}}"#,
            "\n"
        ),
    )
    .unwrap();
    assert!(
        wait_for(&ix, 10, &mut events, |_| hits(&reader, "platypie") == 1),
        "a session written in the watched folder never showed up: {events:?}"
    );
}

/// How many folders the last `Watching::Live` event says are watched.
fn live_roots(events: &[IndexEvent]) -> Option<usize> {
    events.iter().rev().find_map(|e| match e {
        IndexEvent::Watching(Watching::Live { roots }) => Some(*roots),
        _ => None,
    })
}

#[test]
fn polling_picks_up_new_sessions_when_watching_is_unavailable() {
    let fx = Fixture::new("cla");
    let core = Aigrep::open(fx.env()).unwrap();
    let reader = core.reader().unwrap();
    let ix = Indexer::spawn(
        core,
        LiveOptions {
            watch: false,
            poll: Some(Duration::from_millis(200)),
            ..LiveOptions::default()
        },
    );
    let mut events = vec![];
    assert!(wait_for(&ix, 10, &mut events, |e| finished(e) == 1));
    assert!(events
        .iter()
        .any(|e| matches!(e, IndexEvent::Watching(Watching::Polling { .. }))));

    add_session(fx.home.path(), "quokkafish");
    assert!(wait_for(&ix, 10, &mut events, |_| hits(
        &reader,
        "quokkafish"
    ) == 1));
    assert!(events
        .iter()
        .any(|e| matches!(e, IndexEvent::Started(Trigger::Poll))));
}

#[test]
fn reindexing_on_request_reports_its_own_start() {
    let fx = Fixture::new("cla");
    let core = Aigrep::open(fx.env()).unwrap();
    let ix = Indexer::spawn(core, LiveOptions::manual());
    let mut events = vec![];
    assert!(wait_for(&ix, 10, &mut events, |e| finished(e) == 1));
    ix.reindex();
    assert!(wait_for(&ix, 10, &mut events, |e| finished(e) == 2));
    assert!(events
        .iter()
        .any(|e| matches!(e, IndexEvent::Started(Trigger::Reindex))));
}

#[test]
fn following_the_stores_can_be_turned_off_and_on_while_the_indexer_runs() {
    let fx = Fixture::new("cla");
    let core = Aigrep::open(fx.env()).unwrap();
    let reader = core.reader().unwrap();
    let ix = Indexer::spawn(core, LiveOptions::default());
    let mut events = vec![];
    assert!(wait_for(&ix, 10, &mut events, |e| finished(e) == 1));

    ix.follow(false);
    assert!(wait_for(&ix, 10, &mut events, |e| e.last()
        == Some(&IndexEvent::Watching(Watching::Off))));
    add_session(fx.home.path(), "wallabyte");
    assert!(
        !wait_for(&ix, 2, &mut events, |_| hits(&reader, "wallabyte") > 0),
        "indexed while not following: {events:?}"
    );

    // Back on: what changed meanwhile is picked up, and new changes are followed.
    ix.follow(true);
    assert!(wait_for(&ix, 10, &mut events, |_| hits(
        &reader,
        "wallabyte"
    ) == 1));
    assert!(matches!(
        events.iter().rev().find(|e| matches!(e, IndexEvent::Watching(_))),
        Some(IndexEvent::Watching(Watching::Live { roots })) if *roots > 0
    ));
}

#[test]
fn an_indexer_can_start_without_following_the_stores() {
    let fx = Fixture::new("cla");
    let core = Aigrep::open(fx.env()).unwrap();
    let ix = Indexer::spawn(core, LiveOptions::default().following(false));
    let mut events = vec![];
    assert!(wait_for(&ix, 10, &mut events, |e| finished(e) == 1));
    assert_eq!(events[0], IndexEvent::Watching(Watching::Off));
}

/// The core on `fx` with the tiny test model installed and nothing embedded yet.
fn with_tiny_model(fx: &Fixture) -> Aigrep {
    let mut core = Aigrep::open(fx.env()).unwrap();
    let tiny = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/semantic/tiny");
    core.install_semantic_model(&tiny).unwrap();
    core
}

fn coverage(reader: &Aigrep) -> (usize, usize) {
    let s = reader.semantic_status().unwrap().expect("semantic is on");
    (s.embedded, s.total)
}

#[test]
fn the_indexer_embeds_every_message_in_the_background_then_new_ones_as_they_arrive() {
    let fx = Fixture::new("cla");
    let core = with_tiny_model(&fx);
    let reader = core.reader().unwrap();
    let ix = Indexer::spawn(core, LiveOptions::default());
    let mut events = vec![];
    assert!(
        wait_for(&ix, 20, &mut events, |_| {
            let (embedded, total) = coverage(&reader);
            total > 0 && embedded == total
        }),
        "never fully covered: {events:?}"
    );
    assert!(events
        .iter()
        .any(|e| matches!(e, IndexEvent::Embedded { messages } if *messages > 0)));
    let (_, before) = coverage(&reader);

    add_session(fx.home.path(), "zebracorn");
    assert!(
        wait_for(&ix, 20, &mut events, |_| coverage(&reader)
            == (before + 1, before + 1)),
        "the new message was never embedded: {:?}",
        coverage(&reader)
    );
}

#[test]
fn without_a_semantic_model_the_indexer_embeds_nothing() {
    let fx = Fixture::new("cla");
    let core = Aigrep::open(fx.env()).unwrap();
    let ix = Indexer::spawn(core, LiveOptions::manual());
    let mut events = vec![];
    assert!(wait_for(&ix, 10, &mut events, |e| finished(e) == 1));
    std::thread::sleep(Duration::from_millis(200));
    while let Some(ev) = ix.try_recv() {
        events.push(ev);
    }
    assert!(!events
        .iter()
        .any(|e| matches!(e, IndexEvent::Embedded { .. })));
}
