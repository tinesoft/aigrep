//! Seam 1: what aigrep can't read or list is never taken for what a harness no longer keeps,
//! whatever the harness, through the `aigrep-core` facade.
#![cfg(unix)]

mod common;

use std::fs::{self, File, Permissions};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use aigrep_core::{Aigrep, Query, RescanSummary};
use common::lines::{found, pair, LinesHome};
use common::{fixture_codes, Fixture};
use rusqlite::Connection;

const DELETE: &str = "[index]\nremoved = \"delete\"\n";

fn rescan(core: &mut Aigrep) -> RescanSummary {
    core.rescan(&mut |_| {}).unwrap()
}

/// Runs `f` while `path` has the permissions `mode`.
fn with_mode<T>(path: &Path, mode: u32, f: impl FnOnce() -> T) -> T {
    let before = fs::metadata(path).unwrap().permissions();
    fs::set_permissions(path, Permissions::from_mode(mode)).unwrap();
    let denied = if path.is_dir() {
        fs::read_dir(path).is_err()
    } else {
        File::open(path).is_err()
    };
    assert!(
        denied,
        "permissions don't bind root: run the tests as a user"
    );
    let out = f();
    fs::set_permissions(path, before).unwrap();
    out
}

/// Every folder and file under `root`.
fn tree(root: &Path) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let (mut dirs, mut files) = (vec![root.to_path_buf()], vec![]);
    let mut next = 0;
    while next < dirs.len() {
        for entry in fs::read_dir(&dirs[next]).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
            } else {
                files.push(path);
            }
        }
        next += 1;
    }
    (dirs, files)
}

/// Every session the index shows: harness, id, whether it is removed, and its message count.
fn sessions(core: &Aigrep) -> Vec<(String, String, bool, usize)> {
    let query = Query::literal("removed:yes,no").with_limit(None);
    let mut out: Vec<_> = core
        .search(&query)
        .unwrap()
        .groups
        .iter()
        .flat_map(|g| &g.sessions)
        .map(|s| {
            let key = &s.session.key;
            let messages = core.session_messages(key).unwrap().len();
            let code = key.harness.code().to_string();
            (code, key.id.clone(), s.session.removed, messages)
        })
        .collect();
    out.sort();
    out
}

fn indexed(code: &str, config: &str) -> (Fixture, Aigrep) {
    let fx = Fixture::new(code);
    fs::write(fx.aigrep_home.path().join("config.toml"), config).unwrap();
    let mut core = Aigrep::open(fx.env()).unwrap();
    rescan(&mut core);
    (fx, core)
}

#[test]
fn a_folder_that_cannot_be_listed_keeps_every_session_of_any_harness() {
    // Under `delete` a session wrongly taken for a removed one is gone.
    for code in fixture_codes() {
        let (fx, mut core) = indexed(&code, DELETE);
        let before = sessions(&core);
        assert!(!before.is_empty(), "{code}");
        for dir in tree(fx.home.path()).0 {
            // Files in it can still be opened by name, but not found.
            with_mode(&dir, 0o311, || {
                rescan(&mut core);
                assert_eq!(sessions(&core), before, "{code}: {}", dir.display());
                core.reindex(&mut |_| {}).unwrap();
                assert_eq!(sessions(&core), before, "{code}: {}", dir.display());
            });
        }
    }
}

#[test]
fn a_file_that_cannot_be_read_keeps_every_session_of_any_harness() {
    for code in fixture_codes() {
        let (fx, mut core) = indexed(&code, DELETE);
        let before = sessions(&core);
        for file in tree(fx.home.path()).1 {
            with_mode(&file, 0, || core.reindex(&mut |_| {}).unwrap());
            assert_eq!(sessions(&core), before, "{code}: {}", file.display());
        }
    }
}

/// Stores that hold many sessions in one file, and an edit that leaves one or more of them
/// unreadable.
const PARTLY_READABLE: &[(&str, &str, &str)] = &[
    (
        "zed",
        ".local/share/zed/threads/threads.db",
        "UPDATE threads SET data_type = 'json', data = CAST('{\"version\":\"9.9.9\"}' AS BLOB)
         WHERE id = (SELECT MIN(id) FROM threads)",
    ),
    (
        "zed",
        ".local/share/zed/threads/threads.db",
        "UPDATE threads SET data = x'00' WHERE summary = 'Find reconnect callers'",
    ),
    (
        "gse",
        ".local/share/goose/sessions/sessions.db",
        "UPDATE messages SET content_json = x'00' WHERE id = (SELECT MAX(id) FROM messages)",
    ),
    (
        "dvn",
        ".local/share/devin/cli/sessions.db",
        "UPDATE message_nodes SET chat_message = x'00'",
    ),
    (
        "opc",
        ".local/share/opencode/opencode.db",
        "UPDATE session SET time_created = 'never'; UPDATE session_v2 SET time_created = 'never'",
    ),
    (
        "kil",
        ".local/share/kilo/kilo.db",
        "UPDATE session SET time_created = 'never'",
    ),
    (
        "kir",
        ".local/share/kiro-cli/data.sqlite3",
        "UPDATE conversations SET value = '{'; UPDATE conversations_v2 SET value = '{'",
    ),
    (
        "kir",
        ".local/share/kiro-cli/data.sqlite3",
        "UPDATE conversations SET value = json_set(value, '$.history', json('[{\"turn\":1}]')) WHERE json_valid(value);
         UPDATE conversations_v2
         SET value = json_set(value, '$.history', json('[{\"turn\":1}]')) WHERE json_valid(value)",
    ),
];

#[test]
fn a_store_file_read_in_part_keeps_the_sessions_it_did_not_give() {
    for config in ["", DELETE] {
        for (code, db, edit) in PARTLY_READABLE {
            let (fx, mut core) = indexed(code, config);
            let before = sessions(&core).len();
            let db = fx.home.path().join(db);
            assert!(db.is_file(), "{}", db.display());
            let conn = Connection::open(&db).unwrap();
            conn.execute_batch(edit).unwrap();
            drop(conn);

            let summary = rescan(&mut core);
            assert_eq!(summary.files_read, 1, "{code}");
            assert!(!core
                .sources()
                .unwrap()
                .iter()
                .all(|s| s.warnings.is_empty()));
            let after = sessions(&core);
            assert_eq!(after.len(), before, "{code}: {edit}");
            assert!(after.iter().all(|s| !s.2), "{code}: {after:?}");
            // And it is read again, in case a later aigrep understands it.
            assert_eq!(rescan(&mut core).files_read, 1, "{code}");
        }
    }
}

#[test]
fn a_store_file_replaced_by_one_that_cannot_be_read_keeps_its_sessions() {
    // VS Code moves a chat from `<id>.json` to `<id>.jsonl`, and stops reading the first.
    let (fx, mut core) = indexed("cpv", DELETE);
    let old = tree(fx.home.path())
        .1
        .into_iter()
        .find(|p| {
            p.extension().is_some_and(|e| e == "json")
                && p.parent().unwrap().ends_with("chatSessions")
                && !p.with_extension("jsonl").exists()
        })
        .unwrap();
    let before = sessions(&core);
    let new = old.with_extension("jsonl");
    fs::write(&new, "").unwrap();
    with_mode(&new, 0, || rescan(&mut core));
    assert_eq!(sessions(&core), before);

    let chat: serde_json::Value = serde_json::from_slice(&fs::read(&old).unwrap()).unwrap();
    let log = serde_json::json!({ "kind": 0, "v": chat });
    fs::write(&new, format!("{log}\n")).unwrap();
    rescan(&mut core);
    assert_eq!(sessions(&core), before);
}

#[test]
fn sessions_stay_while_the_settings_that_find_them_cannot_be_read() {
    let fx = Fixture::empty();
    let history = fx.home.path().join("elsewhere/app/.aider.chat.history.md");
    fs::create_dir_all(history.parent().unwrap()).unwrap();
    fs::write(
        &history,
        "\n# aider chat started at 2026-11-01 10:00:00\n\n#### alpha question\n\nan answer\n",
    )
    .unwrap();
    let config = fx.aigrep_home.path().join("config.toml");
    fs::write(&config, "project_roots = [\"elsewhere\"]\n").unwrap();
    let mut core = Aigrep::open(fx.env()).unwrap();
    rescan(&mut core);
    let before = sessions(&core);
    assert_eq!(before.len(), 1);

    with_mode(&config, 0, || rescan(&mut core));
    assert_eq!(sessions(&core), before);
    fs::write(&config, "project_roots = [\"elsewhere\"\n").unwrap();
    rescan(&mut core);
    assert_eq!(sessions(&core), before);
}

#[test]
fn a_store_file_that_came_back_unreadable_is_tried_until_it_can_be_read() {
    for prune in [false, true] {
        let home = LinesHome::new();
        home.write("new/a.txt", &[("s1", "alpha")]);
        let mut core = home.open();
        rescan(&mut core);
        home.remove("new/a.txt");
        rescan(&mut core);

        home.write("new/a.txt", &[("s1", "alpha")]);
        with_mode(&home.path("new/a.txt"), 0, || {
            rescan(&mut core);
            assert_eq!(core.removed_count().unwrap(), 1);
            if prune {
                assert_eq!(core.prune_removed().unwrap(), 1);
                rescan(&mut core);
            }
        });
        // Its time and size are the same: only the permission changed.
        assert_eq!(rescan(&mut core).files_read, 1);
        assert_eq!(found(&core, "alpha"), [pair("s1", "new")]);
        assert_eq!(core.removed_count().unwrap(), 0);
        assert_eq!(rescan(&mut core).files_read, 0);
    }
}
