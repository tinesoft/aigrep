//! Seam 1: SQLite stores (opencode) read through the core's snapshot copy.

mod common;

use std::fs;
use std::time::{Duration, SystemTime};

use aigrep_core::{Aigrep, Query, SearchResults};
use common::Fixture;

fn opencode_db(fx: &Fixture) -> std::path::PathBuf {
    fx.home.path().join(".local/share/opencode/opencode.db")
}

/// (session id, hit text) for every opencode hit.
fn opc_hits(results: &SearchResults) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = results
        .groups
        .iter()
        .filter(|g| g.harness == Some(aigrep_core::HarnessId::Opc))
        .flat_map(|g| &g.sessions)
        .flat_map(|s| {
            s.hits
                .iter()
                .map(|h| (s.session.key.id.clone(), h.text.clone()))
        })
        .collect();
    out.sort();
    out
}

#[test]
fn a_session_kept_by_several_store_generations_is_found_once_from_the_newest() {
    let fx = Fixture::new("opc");
    let mut core = Aigrep::open(fx.env()).unwrap();
    core.rescan(&mut |_| {}).unwrap();

    let found = opc_hits(&core.search(&Query::literal("checkout question")).unwrap());
    assert_eq!(found, vec![]);
    let found = opc_hits(&core.search(&Query::literal("checkout slow")).unwrap());
    assert_eq!(
        found,
        vec![("ses_A".into(), "Why is checkout slow?".into())]
    );
}

#[test]
fn rows_still_in_the_write_ahead_log_are_indexed() {
    let fx = Fixture::new("opc");
    // A live opencode holds the database open; its latest rows sit in the -wal file.
    let live = rusqlite::Connection::open(opencode_db(&fx)).unwrap();
    live.pragma_update(None, "wal_autocheckpoint", 0).unwrap();
    live.execute_batch(
        "INSERT INTO session_v2 (id, project_id, directory, title, time_created, time_updated)
             VALUES ('ses_W', 'prj_shop', '/home/user/proj/shop', 'Live', 1764600000000, 1764600000000);
         INSERT INTO session_message (id, session_id, type, seq, time_created, time_updated, data)
             VALUES ('msg_W1', 'ses_W', 'user', 1, 1764600000000, 1764600000000,
                     '{\"text\":\"Only in the write-ahead log\"}');",
    )
    .unwrap();
    assert!(fx
        .home
        .path()
        .join(".local/share/opencode/opencode.db-wal")
        .exists());

    let mut core = Aigrep::open(fx.env()).unwrap();
    core.rescan(&mut |_| {}).unwrap();
    let found = opc_hits(&core.search(&Query::literal("write-ahead")).unwrap());
    assert_eq!(
        found,
        vec![("ses_W".into(), "Only in the write-ahead log".into())]
    );
    drop(live);
}

#[test]
fn a_database_is_reread_when_only_its_wal_file_changes() {
    let fx = Fixture::new("opc");
    let mut core = Aigrep::open(fx.env()).unwrap();
    core.rescan(&mut |_| {}).unwrap();
    assert_eq!(core.rescan(&mut |_| {}).unwrap().files_read, 0);

    let wal = fs::File::create(opencode_db(&fx).with_extension("db-wal")).unwrap();
    wal.set_modified(SystemTime::now() + Duration::from_secs(60))
        .unwrap();
    drop(wal);

    let again = core.rescan(&mut |_| {}).unwrap();
    assert_eq!(again.files_read, 1);
}

#[test]
fn snapshot_copies_are_deleted_after_reading() {
    let fx = Fixture::new("opc");
    let mut core = Aigrep::open(fx.env()).unwrap();
    core.rescan(&mut |_| {}).unwrap();

    let mut left: Vec<String> = walk(fx.aigrep_home.path());
    left.retain(|p| !p.starts_with("index.db"));
    assert_eq!(left, Vec::<String>::new());
}

fn walk(dir: &std::path::Path) -> Vec<String> {
    let mut out = vec![];
    for e in fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            out.extend(walk(&p));
        } else {
            out.push(p.file_name().unwrap().to_string_lossy().into_owned());
        }
    }
    out
}
