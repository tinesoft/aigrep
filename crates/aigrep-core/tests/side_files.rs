//! Seam 1: a rebuild also asks about the sessions whose main file is as it was, when the files
//! beside it no longer give their messages. Through the `aigrep-core` facade.
#![cfg(unix)]

mod common;

use std::collections::BTreeMap;
use std::fs::{self, File, Permissions};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::thread;

use aigrep_core::{Aigrep, AtStake, DroppedSessions, Env, Error, Query, SessionKey};
use common::{fixture_codes, manifest, Fixture};
use rusqlite::Connection;
use tempfile::TempDir;

const SCHEMA: i32 = 1 << 20;

/// Every folder and file under `root`, `root` left out.
fn tree(root: &Path) -> Vec<PathBuf> {
    let mut out = vec![root.to_path_buf()];
    let mut next = 0;
    while next < out.len() {
        if out[next].is_dir() {
            out.extend(fs::read_dir(&out[next]).unwrap().map(|e| e.unwrap().path()));
        }
        next += 1;
    }
    out.split_off(1)
}

/// How a file or a folder stops giving what it holds.
#[derive(Debug, Clone, Copy)]
enum Harm {
    Closed,
    Deleted,
}

/// Runs `f` while `path` is closed or gone. Its own time and size stay as they were.
fn harmed<T>(path: &Path, harm: Harm, f: impl FnOnce() -> T) -> T {
    match harm {
        Harm::Closed => {
            let before = fs::metadata(path).unwrap().permissions();
            fs::set_permissions(path, Permissions::from_mode(0o000)).unwrap();
            let out = f();
            fs::set_permissions(path, before).unwrap();
            out
        }
        Harm::Deleted => {
            let folder = path.parent().unwrap();
            let changed = fs::metadata(folder).unwrap().modified().unwrap();
            let away = TempDir::new().unwrap();
            fs::rename(path, away.path().join("it")).unwrap();
            let out = f();
            fs::rename(away.path().join("it"), path).unwrap();
            File::open(folder).unwrap().set_modified(changed).unwrap();
            out
        }
    }
}

/// The store file of each session in the index, and how many messages it has.
fn sessions(core: &Aigrep) -> BTreeMap<SessionKey, (PathBuf, usize)> {
    let query = Query::literal("removed:yes,no").with_limit(None);
    let found = core.search(&query).unwrap();
    let sessions = found.groups.iter().flat_map(|g| &g.sessions);
    sessions
        .map(|s| {
            let key = s.session.key.clone();
            let n = core.session_messages(&key).unwrap().len();
            (key, (s.session.source_path.clone(), n))
        })
        .collect()
}

/// What an index built from the stores as they are now holds.
fn built_anew(fx: &Fixture) -> BTreeMap<SessionKey, (PathBuf, usize)> {
    let elsewhere = TempDir::new().unwrap();
    let env = Env::new(
        fx.home.path().to_path_buf(),
        fx.home.path().join(".local/share"),
        [(
            "AIGREP_HOME".to_string(),
            elsewhere.path().display().to_string(),
        )],
    );
    let mut core = Aigrep::open(env).unwrap();
    core.rescan(&mut |_| {}).unwrap();
    sessions(&core)
}

fn refused<T>(result: aigrep_core::Result<T>) -> Option<DroppedSessions> {
    match result {
        Ok(_) => None,
        Err(Error::WouldDropRemoved(AtStake::Sessions(dropped))) => Some(*dropped),
        Err(e) => panic!("another error: {e}"),
    }
}

fn count(dropped: Option<DroppedSessions>) -> usize {
    dropped.map_or(0, |d| d.count())
}

/// Turns the index into one of a schema that didn't record the files beside a store file.
fn before_side_files(index: &Path) {
    let conn = Connection::open(index).unwrap();
    conn.execute_batch(
        "ALTER TABLE store_files DROP COLUMN beside;
         ALTER TABLE store_files DROP COLUMN lost;",
    )
    .unwrap();
    conn.pragma_update(None, "user_version", 7 * SCHEMA)
        .unwrap();
}

fn fixture(code: &str) -> Fixture {
    let fx = Fixture::new(code.trim_end_matches("-legacy"));
    if code == "opc-legacy" {
        for db in ["opencode.db", "opencode-canary.db"] {
            let db = fx.home.path().join(".local/share/opencode").join(db);
            fs::remove_file(db).unwrap();
        }
    }
    fx
}

/// The harnesses whose sessions can each be made of several files.
const SEVERAL_FILES: &[&str] = &[
    "cln",
    "cpc",
    "grk",
    "kil",
    "kir",
    "opc",
    "opc-legacy",
    "vib",
];

/// The fixtures, and opencode's before it had a database.
fn codes() -> Vec<String> {
    let mut codes = fixture_codes();
    codes.push("opc-legacy".into());
    codes
}

/// The files and folders of a harness's fixture that, closed or gone, make a rebuild ask about
/// other sessions than the ones it would lose.
fn wrongly_asked(code: &str, older: bool) -> Vec<String> {
    let fx = fixture(code);
    let mut core = Aigrep::open(fx.env()).unwrap();
    core.rescan(&mut |_| {}).unwrap();
    let before = sessions(&core);
    drop(core);
    let index = fx.aigrep_home.path().join("index.db");
    if older {
        before_side_files(&index);
    } else {
        let conn = Connection::open(&index).unwrap();
        conn.pragma_update(None, "user_version", 9 * SCHEMA)
            .unwrap();
    }
    let index = manifest(fx.aigrep_home.path());
    let mut wrong = vec![];
    for path in tree(fx.home.path()) {
        for harm in [Harm::Closed, Harm::Deleted] {
            let (asked, now) = harmed(&path, harm, || {
                let asked = count(refused(Aigrep::open(fx.env()).map(drop)));
                if asked > 0 {
                    assert_eq!(manifest(fx.aigrep_home.path()), index);
                }
                // A silent rebuild replaced it.
                for (file, bytes) in &index {
                    fs::write(fx.aigrep_home.path().join(file), bytes).unwrap();
                }
                (asked, built_anew(&fx))
            });
            // A session read from another store file by now has another copy: it isn't lost.
            let lost = before.iter().filter(|(key, (file, messages))| {
                now.get(key)
                    .is_none_or(|(now_in, now)| now_in == file && now < messages)
            });
            let lost = lost.count();
            if asked != lost {
                let path = path.display();
                wrong.push(format!(
                    "{code}, {harm:?}: asks {asked}, loses {lost}: {path}"
                ));
            }
        }
    }
    wrong
}

/// Whatever file or folder of any harness is closed or gone, a rebuild asks about exactly the
/// sessions that an index built anew would lack, or hold with fewer messages.
#[test]
fn a_rebuild_asks_about_exactly_the_sessions_it_would_lose_messages_of() {
    let wrong: Vec<String> = thread::scope(|scope| {
        let runs: Vec<_> = codes()
            .into_iter()
            .flat_map(|code| {
                // Only sessions of several files need what an older index lacks.
                let older = SEVERAL_FILES.contains(&code.as_str());
                [(code.clone(), false)]
                    .into_iter()
                    .chain(older.then_some((code, true)))
            })
            .map(|(code, older)| scope.spawn(move || wrongly_asked(&code, older)))
            .collect();
        runs.into_iter().flat_map(|r| r.join().unwrap()).collect()
    });
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_session_without_its_side_files_is_asked_about_until_they_are_back() {
    // Under `delete` too: no rescan would drop it, since its main file is as it was.
    for config in ["", "[index]\nremoved = \"delete\"\n"] {
        for harm in [Harm::Closed, Harm::Deleted] {
            let fx = fixture("opc-legacy");
            fs::write(fx.aigrep_home.path().join("config.toml"), config).unwrap();
            let mut core = Aigrep::open(fx.env()).unwrap();
            core.rescan(&mut |_| {}).unwrap();
            let before = sessions(&core);
            let storage = fx.home.path().join(".local/share/opencode/storage");
            harmed(&storage.join("message/ses_F"), harm, || {
                assert_eq!(core.rescan(&mut |_| {}).unwrap().files_read, 0);
                assert_eq!(sessions(&core), before);
                let dropped = refused(core.check_rebuild()).unwrap();
                assert_eq!((dropped.count(), dropped.unreadable), (1, 1), "{harm:?}");
                assert_eq!(core.removable().unwrap().count(), 0, "{harm:?}");
            });
            assert_eq!(refused(core.check_rebuild()), None, "{harm:?}");
        }
    }
}

#[test]
fn a_kiro_subagent_session_is_removed_with_its_parent() {
    let fx = fixture("kir");
    let mut core = Aigrep::open(fx.env()).unwrap();
    core.rescan(&mut |_| {}).unwrap();
    let before = sessions(&core).len();
    let cwd = fx.home.path().join(".kiro/sessions/5d41402abc4b2a76");
    fs::remove_file(cwd.join("sess_k3000000-0000-4000-8000-000000000001/messages.jsonl")).unwrap();
    core.rescan(&mut |_| {}).unwrap();
    assert_eq!(sessions(&core).len(), before);
    assert_eq!(core.removed_count().unwrap(), 2);
}
