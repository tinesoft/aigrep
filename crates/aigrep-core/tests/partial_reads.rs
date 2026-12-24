//! Seam 1: a store file read in part keeps only the sessions it may still hold, through the
//! `aigrep-core` facade. A warning that lost no session changes nothing.

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use aigrep_core::{Aigrep, AtStake, DroppedSessions, Error, HarnessId, SessionKey};
use common::Fixture;
use rusqlite::Connection;

const KEEP: &str = "";
const DELETE: &str = "[index]\nremoved = \"delete\"\n";

/// One harness's fixture, indexed, its many-session database at `db`.
struct Store {
    fx: Fixture,
    core: Aigrep,
    db: PathBuf,
    harness: HarnessId,
}

impl Store {
    /// Indexed under `config` once `edit` has run on the database at `db` in the home.
    fn new(code: &str, db: &str, config: &str, edit: &str) -> Self {
        let fx = Fixture::new(code);
        fs::write(fx.aigrep_home.path().join("config.toml"), config).unwrap();
        let db = fx.home.path().join(db);
        run(&db, edit);
        let mut core = Aigrep::open(fx.env()).unwrap();
        core.rescan(&mut |_| {}).unwrap();
        let harness = HarnessId::from_code(code).unwrap();
        Store {
            fx,
            core,
            db,
            harness,
        }
    }

    fn edit(&self, sql: &str) {
        run(&self.db, sql);
    }

    /// Rescans; how many store files it read.
    fn rescan(&mut self) -> usize {
        self.core.rescan(&mut |_| {}).unwrap().files_read
    }

    /// Whether the index marks the session removed; `None` when it doesn't hold it.
    fn removed(&self, id: &str) -> Option<bool> {
        let key = SessionKey {
            harness: self.harness,
            id: id.into(),
        };
        self.core.session(&key).unwrap().map(|s| s.removed)
    }

    /// What opening the index refuses over, once its format has changed.
    fn at_stake_in_another_format(self) -> Option<DroppedSessions> {
        drop(self.core);
        let index = Connection::open(self.fx.aigrep_home.path().join("index.db")).unwrap();
        let version: i32 = index
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        index
            .pragma_update(None, "user_version", version + 1)
            .unwrap();
        drop(index);
        match Aigrep::open(self.fx.env()) {
            Ok(_) => None,
            Err(Error::WouldDropRemoved(AtStake::Sessions(dropped))) => Some(*dropped),
            Err(e) => panic!("another error: {e}"),
        }
    }
}

fn run(db: &Path, sql: &str) {
    let conn = Connection::open(db).unwrap();
    conn.execute_batch("PRAGMA foreign_keys = OFF").unwrap();
    conn.execute_batch(sql).unwrap();
}

/// Databases of a schema newer than aigrep knows, in which every session still reads: harness,
/// path, the edit that makes it newer, and the id of a session in it.
const NEWER: &[(&str, &str, &str, &str)] = &[
    (
        "gse",
        ".local/share/goose/sessions/sessions.db",
        "INSERT INTO schema_version (version) VALUES (999)",
        "20251101_2",
    ),
    (
        "dvn",
        ".local/share/devin/cli/sessions.db",
        "INSERT INTO refinery_schema_history (version) VALUES (999)",
        "quiet-lynx",
    ),
];

#[test]
fn a_session_deleted_from_a_store_of_a_newer_schema_is_removed() {
    for (config, removed) in [(KEEP, Some(true)), (DELETE, None)] {
        for (code, db, newer, id) in NEWER {
            let mut store = Store::new(code, db, config, newer);
            assert_eq!(store.removed(id), Some(false), "{code}");
            store.edit(&format!("DELETE FROM sessions WHERE id = '{id}'"));

            store.rescan();
            assert_eq!(store.removed(id), removed, "{code}");
            let sources = store.core.sources().unwrap();
            assert!(sources.iter().any(|s| !s.warnings.is_empty()), "{code}");
            // Nothing in it is left to find.
            assert_eq!(store.rescan(), 0, "{code}");
        }
    }
}

#[test]
fn a_store_of_a_newer_schema_can_be_read_by_a_rebuild() {
    for (code, db, newer, id) in NEWER {
        let store = Store::new(code, db, KEEP, newer);
        store.edit(&format!("DELETE FROM sessions WHERE id = '{id}'"));
        let dropped = store.at_stake_in_another_format().unwrap();
        assert_eq!((dropped.count(), dropped.unreadable), (1, 0), "{code}");
    }
}

const ZED: &str = ".local/share/zed/threads/threads.db";
/// Two threads of the Zed fixture that read fine. It holds two more that never did: one of an
/// unknown version, one corrupt.
const DOCS: &str = "33333333-cccc-4ccc-8ccc-333333333333";
const SCRATCH: &str = "44444444-dddd-4ddd-8ddd-444444444444";

/// Edits that leave one thread unreadable: an unknown version, and corrupt data.
fn unreadable(id: &str) -> [String; 2] {
    [
        format!(
            "UPDATE threads SET data_type = 'json', data = CAST('{{\"version\":\"9.9.9\"}}' AS BLOB)
             WHERE id = '{id}'"
        ),
        format!("UPDATE threads SET data = x'00' WHERE id = '{id}'"),
    ]
}

fn delete_thread(id: &str) -> String {
    format!("DELETE FROM threads WHERE id = '{id}'")
}

#[test]
fn only_the_threads_that_cannot_be_read_stay_as_they_are() {
    for (config, removed) in [(KEEP, Some(true)), (DELETE, None)] {
        for edit in unreadable(DOCS) {
            let mut store = Store::new("zed", ZED, config, "");
            store.edit(&edit);
            store.edit(&delete_thread(SCRATCH));
            store.rescan();
            assert_eq!(store.removed(DOCS), Some(false), "{edit}");
            assert_eq!(store.removed(SCRATCH), removed, "{edit}");

            // Deleted for good, the unreadable one goes too.
            store.edit(&delete_thread(DOCS));
            store.rescan();
            assert_eq!(store.removed(DOCS), removed, "{edit}");
            assert_eq!(store.rescan(), 0, "nothing in it is left to find");
        }
    }
}

#[test]
fn a_rebuild_asks_about_the_threads_it_could_not_read_apart_from_the_deleted_ones() {
    for edit in unreadable(DOCS) {
        // Whether or not a rescan has seen them.
        for rescan in [false, true] {
            let mut store = Store::new("zed", ZED, KEEP, "");
            store.edit(&edit);
            store.edit(&delete_thread(SCRATCH));
            if rescan {
                store.rescan();
            }
            let dropped = store.at_stake_in_another_format().unwrap();
            assert_eq!((dropped.count(), dropped.unreadable), (2, 1), "{edit}");
        }
    }
}

#[test]
fn threads_that_were_never_read_are_nothing_to_ask_about() {
    let store = Store::new("zed", ZED, KEEP, "");
    assert_eq!(store.at_stake_in_another_format(), None);
}

#[test]
fn a_store_of_a_newer_schema_without_any_session_keeps_them_all() {
    // It may keep them in another table by now.
    for (code, db, newer, id) in NEWER {
        let mut store = Store::new(code, db, DELETE, "");
        store.edit(newer);
        store.edit("DELETE FROM sessions");
        store.rescan();
        assert_eq!(store.removed(id), Some(false), "{code}");
    }
}

#[test]
fn an_aider_session_goes_unless_its_header_may_be_a_garbled_one() {
    let session = |at: &str, text: &str| {
        format!("\n# aider chat started at 2026-11-01 {at}\n\n#### {text}\n\nan answer\n")
    };
    let (first, second) = (session("10:00:00", "alpha"), session("11:00:00", "bravo"));
    // What takes the first session's place, and whether it is removed.
    for (instead, removed) in [
        (String::new(), true),
        ("#### the end of a question\n".into(), true),
        (session("99:00:00", "alpha"), false),
        (session("10:00", "alpha"), false),
    ] {
        let fx = Fixture::empty();
        let config = fx.aigrep_home.path().join("config.toml");
        fs::write(config, "project_roots = [\"code\"]\n").unwrap();
        let history = fx.home.path().join("code/app/.aider.chat.history.md");
        fs::create_dir_all(history.parent().unwrap()).unwrap();
        fs::write(&history, format!("{first}{second}")).unwrap();
        let mut core = Aigrep::open(fx.env()).unwrap();
        core.rescan(&mut |_| {}).unwrap();
        assert_eq!(core.stats().unwrap().sessions, 2);

        fs::write(&history, format!("{instead}{second}")).unwrap();
        core.rescan(&mut |_| {}).unwrap();
        assert_eq!(core.removed_count().unwrap() == 1, removed, "{instead:?}");
    }
}
