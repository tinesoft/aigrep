//! Zed, goose and Devin: store paths on each OS, schema warnings and duplicate copies.

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use aigrep_core::adapters::{discover, read_store, registry, Adapter, AdapterWarning, Collect};
use aigrep_core::{Aigrep, Env, HarnessId, Query};
use common::Fixture;

fn adapter(code: HarnessId) -> &'static dyn Adapter {
    *registry().iter().find(|a| a.info().id == code).unwrap()
}

fn env(home: &Path, aigrep_home: &Path, vars: &[(&str, PathBuf)]) -> Env {
    let mut all: Vec<(String, String)> = vars
        .iter()
        .map(|(k, v)| (k.to_string(), v.display().to_string()))
        .collect();
    all.push(("AIGREP_HOME".into(), aigrep_home.display().to_string()));
    Env::new(home.to_path_buf(), home.join(".local/share"), all)
}

/// Moves the fixture's Linux store dir to `to` (relative to the home) and returns what the
/// adapter discovers there, relative to the home.
fn discovered_after_move(
    code: HarnessId,
    from: &str,
    to: &str,
    vars: &[(&str, &str)],
) -> Vec<PathBuf> {
    let fx = Fixture::new(code.code());
    let home = fx.home.path();
    fs::create_dir_all(home.join(to).parent().unwrap()).unwrap();
    fs::rename(home.join(from), home.join(to)).unwrap();
    let vars: Vec<(&str, PathBuf)> = vars.iter().map(|(k, v)| (*k, home.join(v))).collect();
    let env = env(home, fx.aigrep_home.path(), &vars);
    discover(adapter(code), &env)
        .files
        .into_iter()
        .map(|f| f.path.strip_prefix(home).unwrap().to_path_buf())
        .collect()
}

#[test]
fn zed_store_is_found_in_each_os_data_dir() {
    let from = ".local/share/zed";
    for (to, vars) in [
        ("Library/Application Support/Zed", vec![]), // macOS
        ("AppData/Local/Zed", vec![]),               // Windows, default LOCALAPPDATA
        ("win/local/Zed", vec![("LOCALAPPDATA", "win/local")]),
        ("xdg/zed", vec![("XDG_DATA_HOME", "xdg")]),
        (".var/app/dev.zed.Zed/data/zed", vec![]), // Flatpak
    ] {
        let found = discovered_after_move(HarnessId::Zed, from, to, &vars);
        assert_eq!(found, [Path::new(to).join("threads/threads.db")], "{to}");
    }
}

#[test]
fn goose_store_is_found_in_each_os_data_dir() {
    let from = ".local/share/goose";
    for (to, vars) in [
        ("AppData/Roaming/Block/goose/data", vec![]), // Windows, default APPDATA
        ("roam/Block/goose/data", vec![("APPDATA", "roam")]),
        ("xdg/goose", vec![("XDG_DATA_HOME", "xdg")]),
        ("root/data", vec![("GOOSE_PATH_ROOT", "root")]),
    ] {
        let found = discovered_after_move(HarnessId::Gse, from, to, &vars);
        let dir = Path::new(to).join("sessions");
        assert_eq!(
            found,
            [
                dir.join("sessions.db"),
                dir.join("20250320_101500.jsonl"),
                dir.join("20250325_200615.jsonl")
            ],
            "{to}"
        );
    }
}

#[test]
fn devin_store_is_found_in_each_os_data_dir() {
    let from = ".local/share/devin/cli";
    for (to, vars) in [
        ("Library/Application Support/devin/cli", vec![]), // macOS (third-party reader)
        ("AppData/Roaming/devin/cli", vec![]),             // Windows, default APPDATA
        ("roam/devin/cli", vec![("APPDATA", "roam")]),
        ("AppData/Local/devin/cli", vec![]),
        ("moved", vec![("DEVIN_SESSIONS_DIR", "moved")]),
        ("xdg/devin/cli", vec![("XDG_DATA_HOME", "xdg")]),
    ] {
        let found = discovered_after_move(HarnessId::Dvn, from, to, &vars);
        assert_eq!(found, [Path::new(to).join("sessions.db")], "{to}");
    }
}

/// Reads a fixture after `edit` ran SQL on its database.
fn warnings_after(code: HarnessId, db: &str, edit: &str) -> Vec<AdapterWarning> {
    let fx = Fixture::new(code.code());
    let conn = rusqlite::Connection::open(fx.home.path().join(db)).unwrap();
    conn.execute_batch(edit).unwrap();
    drop(conn);
    let env = fx.env();
    let mut sink = Collect::default();
    for file in discover(adapter(code), &env).files {
        read_store(adapter(code), &file, &env, &mut sink);
    }
    assert!(!sink.sessions.is_empty(), "a newer schema is still read");
    sink.warnings
        .into_iter()
        .filter(|w| matches!(w, AdapterWarning::UnknownSchema { .. }))
        .collect()
}

#[test]
fn newer_schemas_are_read_with_a_warning() {
    assert_eq!(
        warnings_after(
            HarnessId::Gse,
            ".local/share/goose/sessions/sessions.db",
            "INSERT INTO schema_version (version) VALUES (19);"
        ),
        [AdapterWarning::UnknownSchema {
            version: "goose schema 19".into()
        }]
    );
    assert_eq!(
        warnings_after(
            HarnessId::Dvn,
            ".local/share/devin/cli/sessions.db",
            "INSERT INTO refinery_schema_history (version, name) VALUES (22, 'x');"
        ),
        [AdapterWarning::UnknownSchema {
            version: "Devin schema 22".into()
        }]
    );
}

#[test]
fn an_unrelated_database_is_an_unknown_schema() {
    for (code, db) in [
        (HarnessId::Zed, ".local/share/zed/threads/threads.db"),
        (HarnessId::Gse, ".local/share/goose/sessions/sessions.db"),
        (HarnessId::Dvn, ".local/share/devin/cli/sessions.db"),
    ] {
        let fx = Fixture::empty();
        let path = fx.home.path().join(db);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch("CREATE TABLE other (x);").unwrap();
        drop(conn);
        let env = fx.env();
        let mut sink = Collect::default();
        for file in discover(adapter(code), &env).files {
            read_store(adapter(code), &file, &env, &mut sink);
        }
        assert!(sink.sessions.is_empty());
        assert!(
            matches!(&sink.warnings[..], [AdapterWarning::UnknownSchema { .. }]),
            "{code:?}: {:?}",
            sink.warnings
        );
    }
}

/// (session id, hit text) for every hit of one harness.
fn hits(core: &Aigrep, text: &str, harness: HarnessId) -> Vec<(String, String)> {
    let found = core.search(&Query::literal(text)).unwrap();
    let mut out: Vec<(String, String)> = found
        .groups
        .iter()
        .filter(|g| g.harness == Some(harness))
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
fn a_goose_session_in_the_database_and_a_legacy_jsonl_is_found_once_from_the_database() {
    let fx = Fixture::new("gse");
    let mut core = Aigrep::open(fx.env()).unwrap();
    core.rescan(&mut |_| {}).unwrap();
    assert_eq!(hits(&core, "STALE legacy", HarnessId::Gse), vec![]);
    assert_eq!(
        hits(&core, "retry queue", HarnessId::Gse),
        vec![("20250325_200615".into(), "Explain the retry queue".into())]
    );
    // A legacy session goose never imported is still found.
    assert_eq!(
        hits(&core, "release notes", HarnessId::Gse),
        vec![(
            "20250320_101500".into(),
            "Draft the release notes for v2".into()
        )]
    );
}

#[test]
fn the_retired_cascade_store_is_not_read() {
    let fx = Fixture::new("dvn");
    let mut core = Aigrep::open(fx.env()).unwrap();
    core.rescan(&mut |_| {}).unwrap();
    let found = core.search(&Query::literal("cascade sentinel")).unwrap();
    assert!(found.groups.is_empty());
}
