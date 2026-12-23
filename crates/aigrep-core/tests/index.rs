//! Seam 1: the `aigrep-core` facade keeping the index in step with the stores.

mod common;

use std::fs;

use aigrep_core::{Aigrep, Env, HarnessId, Query};
use common::lines::{found, pair, LinesHome};
use common::Fixture;

#[test]
fn a_second_rescan_reads_no_unchanged_store_file() {
    let fx = Fixture::new("cla");
    let mut core = Aigrep::open(fx.env()).unwrap();
    let first = core.rescan(&mut |_| {}).unwrap();
    assert_eq!(first.files_read, 3);

    let second = core.rescan(&mut |_| {}).unwrap();
    assert_eq!(second.files_read, 0);
    assert_eq!(second.files_unchanged, 3);
}

#[test]
fn a_failed_rescan_leaves_no_transaction_open_for_the_next_one() {
    // An Index opened read-only: a rescan that must write fails.
    let fx = Fixture::new("cla");
    Aigrep::open(fx.env()).unwrap().rescan(&mut |_| {}).unwrap();
    fs::remove_file(
        fx.home
            .path()
            .join(".claude/projects/-tmp-gone/22222222-2222-4222-8222-222222222222.jsonl"),
    )
    .unwrap();
    let db = fx.env().index_dir().join("index.db");
    let mut readonly = fs::metadata(&db).unwrap().permissions();
    readonly.set_readonly(true);
    fs::set_permissions(&db, readonly).unwrap();
    let mut core = Aigrep::open(fx.env()).unwrap();

    let first = core.rescan(&mut |_| {}).unwrap_err().to_string();
    let second = core.rescan(&mut |_| {}).unwrap_err().to_string();

    assert!(first.contains("readonly"), "{first}");
    assert_eq!(second, first, "the second rescan fails as the first did");
}

#[test]
fn a_changed_file_rewrites_only_the_sessions_whose_content_changed() {
    let home = LinesHome::new();
    home.write("new/a.txt", &[("s1", "alpha first"), ("s2", "bravo first")]);
    let mut core = home.open();
    core.rescan(&mut |_| {}).unwrap();

    home.write(
        "new/a.txt",
        &[("s1", "alpha first"), ("s2", "bravo second edition")],
    );
    let summary = core.rescan(&mut |_| {}).unwrap();

    assert_eq!(summary.files_read, 1);
    assert_eq!(summary.sessions_written, 1);
    assert_eq!(summary.sessions_unchanged, 1);
    assert_eq!(found(&core, "bravo second"), [pair("s2", "new")]);
    assert_eq!(found(&core, "bravo first"), []);
    assert_eq!(found(&core, "alpha"), [pair("s1", "new")]);
}

#[test]
fn with_removed_delete_the_sessions_the_stores_no_longer_hold_leave_the_index() {
    let home = LinesHome::new();
    home.config("[index]\nremoved = \"delete\"\n");
    home.write("new/a.txt", &[("s1", "alpha"), ("s2", "alpha")]);
    home.write("new/b.txt", &[("s3", "alpha")]);
    let mut core = home.open();
    core.rescan(&mut |_| {}).unwrap();
    assert_eq!(found(&core, "alpha").len(), 3);

    home.write("new/a.txt", &[("s1", "alpha")]);
    home.remove("new/b.txt");
    let summary = core.rescan(&mut |_| {}).unwrap();

    assert_eq!(summary.files_removed, 1);
    assert_eq!((summary.sessions_kept, summary.sessions_deleted), (0, 2));
    assert_eq!(found(&core, "alpha"), [pair("s1", "new")]);
}

#[test]
fn a_session_kept_in_two_stores_shows_once_from_the_higher_priority_store() {
    let home = LinesHome::new();
    home.write("old/a.txt", &[("dup", "charlie")]);
    home.write("new/b.txt", &[("dup", "charlie")]);
    let mut core = home.open();
    core.rescan(&mut |_| {}).unwrap();
    assert_eq!(found(&core, "charlie"), [pair("dup", "new")]);

    home.remove("new/b.txt");
    core.rescan(&mut |_| {}).unwrap();
    assert_eq!(found(&core, "charlie"), [pair("dup", "old")]);

    home.write("new/b.txt", &[("dup", "charlie again")]);
    core.rescan(&mut |_| {}).unwrap();
    assert_eq!(found(&core, "charlie"), [pair("dup", "new")]);
}

#[test]
fn progress_ends_with_every_store_file_done() {
    let home = LinesHome::new();
    home.write("new/a.txt", &[("s1", "alpha")]);
    home.write("old/b.txt", &[("s2", "alpha")]);
    let mut core = home.open();
    let mut events = vec![];
    core.rescan(&mut |p| events.push(p)).unwrap();
    let last = events.last().unwrap();
    assert_eq!(
        (last.done, last.total, last.harness),
        (2, 2, HarnessId::Aid)
    );

    events.clear();
    core.rescan(&mut |p| events.push(p)).unwrap();
    let last = events.last().unwrap();
    assert_eq!((last.done, last.total), (2, 2));
}

#[test]
fn message_text_is_capped_at_64_kb_in_the_index() {
    let home = LinesHome::new();
    let long = format!("delta {} echo", "x".repeat(70 * 1024));
    home.write("new/a.txt", &[("big", &long)]);
    let mut core = home.open();
    core.rescan(&mut |_| {}).unwrap();

    let results = core.search(&Query::literal("delta")).unwrap();
    let hit = &results.groups[0].sessions[0].hits[0];
    assert_eq!(hit.text.len(), 64 * 1024);
    assert_eq!(found(&core, "echo"), []);
}

#[test]
fn rebuild_rereads_every_store_file() {
    let home = LinesHome::new();
    home.write("new/a.txt", &[("s1", "alpha")]);
    home.write("old/b.txt", &[("s2", "alpha")]);
    let mut core = home.open();
    core.rescan(&mut |_| {}).unwrap();

    let summary = core.rebuild(&mut |_| {}).unwrap();
    assert_eq!(summary.files_read, 2);
    assert_eq!(summary.sessions_written, 2);
    assert_eq!(found(&core, "alpha").len(), 2);
}

#[test]
fn an_index_of_another_format_is_deleted_and_rebuilt() {
    let home = LinesHome::new();
    home.write("new/a.txt", &[("s1", "alpha")]);
    let db = home.fx.aigrep_home.path().join("index.db");
    {
        let old = rusqlite::Connection::open(&db).unwrap();
        old.execute_batch("CREATE TABLE sessions (x); PRAGMA user_version = 1;")
            .unwrap();
    }
    let mut core = home.open();
    let summary = core.rescan(&mut |_| {}).unwrap();
    assert_eq!(summary.files_read, 1);
    assert_eq!(found(&core, "alpha"), [pair("s1", "new")]);
}

#[test]
fn a_file_that_is_not_an_index_is_replaced() {
    let home = LinesHome::new();
    home.write("new/a.txt", &[("s1", "alpha")]);
    fs::write(home.fx.aigrep_home.path().join("index.db"), "not sqlite").unwrap();
    let mut core = home.open();
    core.rescan(&mut |_| {}).unwrap();
    assert_eq!(found(&core, "alpha"), [pair("s1", "new")]);
}

#[test]
fn the_index_opens_in_the_data_or_cache_dir_unless_aigrep_home_is_set() {
    use aigrep_core::config::IndexLocation;
    let home = tempfile::TempDir::new().unwrap();
    let data = home.path().join("data");
    let cache = home.path().join("cache");
    let env = |vars: Vec<(String, String)>, at: IndexLocation| {
        Env::new(home.path().to_path_buf(), data.clone(), vars)
            .with_cache_dir(cache.clone())
            .with_index_location(at)
    };

    Aigrep::open(env(vec![], IndexLocation::Data)).unwrap();
    assert!(data.join("aigrep/index.db").is_file());
    assert!(!cache.join("aigrep").exists());

    Aigrep::open(env(vec![], IndexLocation::Cache)).unwrap();
    assert!(cache.join("aigrep/index.db").is_file());
    // The old index is left where it is.
    assert!(data.join("aigrep/index.db").is_file());

    let own = home.path().join("own");
    let vars = vec![("AIGREP_HOME".to_string(), own.display().to_string())];
    Aigrep::open(env(vars, IndexLocation::Cache)).unwrap();
    assert!(own.join("index.db").is_file());
}
