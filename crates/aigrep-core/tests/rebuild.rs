//! Seam 1: a rebuild never drops removed sessions unless the caller confirms (ADR 0007), through
//! the `aigrep-core` facade.

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use aigrep_core::{Aigrep, AtStake, DroppedSessions, Env, Error, HarnessId, IndexState};
use common::lines::{found, pair, LinesHome};
use common::{manifest, Fixture};
use rusqlite::Connection;

/// One schema version up, in `PRAGMA user_version`.
const NEXT_SCHEMA: i32 = 1 << 20;

/// `s1` and `s2`, of which `s1` is a removed session.
fn home_with_a_removed_session() -> LinesHome {
    let home = LinesHome::new();
    home.write("new/a.txt", &[("s1", "alpha")]);
    home.write("new/b.txt", &[("s2", "alpha")]);
    let mut core = home.open();
    core.rescan(&mut |_| {}).unwrap();
    home.remove("new/a.txt");
    core.rescan(&mut |_| {}).unwrap();
    assert_eq!(core.removed_count().unwrap(), 1);
    home
}

fn db(home: &LinesHome) -> PathBuf {
    home.fx.aigrep_home.path().join("index.db")
}

/// Gives the index another format: `by` is added to its version.
fn bump(db: &Path, by: i32) {
    let conn = Connection::open(db).unwrap();
    let version: i32 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap();
    conn.pragma_update(None, "user_version", version + by)
        .unwrap();
}

/// What a refused `result` says is at stake.
fn at_stake<T>(result: aigrep_core::Result<T>) -> AtStake {
    match result {
        Err(Error::WouldDropRemoved(at_stake)) => at_stake,
        Err(e) => panic!("another error: {e}"),
        Ok(_) => panic!("not refused"),
    }
}

/// The sessions a refused `result` says are at stake.
fn dropped<T>(result: aigrep_core::Result<T>) -> DroppedSessions {
    match at_stake(result) {
        AtStake::Sessions(dropped) => *dropped,
        AtStake::Unreadable(why) => panic!("unreadable: {why}"),
    }
}

fn count<T>(result: aigrep_core::Result<T>) -> usize {
    dropped(result).count()
}

/// Exports the sessions a refused `result` says are at stake.
fn export<T>(env: &Env, result: aigrep_core::Result<T>, dir: &Path) -> Vec<PathBuf> {
    let dropped = dropped(result);
    let mut written = vec![];
    let files = Aigrep::export_dropped(env, &dropped, dir, &mut |n| written.push(n)).unwrap();
    assert_eq!(files.len(), dropped.count());
    assert_eq!(written, (1..=files.len()).collect::<Vec<_>>());
    files
}

fn read_dir(dir: &Path) -> Vec<(String, String)> {
    manifest(dir)
        .into_iter()
        .map(|(p, b)| (p.display().to_string(), String::from_utf8(b).unwrap()))
        .collect()
}

#[test]
fn another_format_with_removed_sessions_is_refused_and_left_byte_identical() {
    // The redaction ruleset, then the schema.
    for by in [1, NEXT_SCHEMA] {
        let home = home_with_a_removed_session();
        bump(&db(&home), by);
        let before = manifest(home.fx.aigrep_home.path());

        for _ in 0..2 {
            assert_eq!(count(home.try_open()), 1);
            assert_eq!(manifest(home.fx.aigrep_home.path()), before);
        }
    }
}

#[test]
fn removed_sessions_still_in_the_wal_are_counted_without_touching_it() {
    let home = home_with_a_removed_session();
    bump(&db(&home), 1);
    // A killed aigrep leaves its last commits in the WAL: `s2` is removed only there.
    let other = Connection::open(db(&home)).unwrap();
    other
        .execute_batch("PRAGMA wal_autocheckpoint = 0; UPDATE sessions SET removed = 1;")
        .unwrap();
    // Under `delete`, only a session marked removed counts.
    home.remove("new/b.txt");
    home.config("[index]\nremoved = \"delete\"\n");
    let before = manifest(home.fx.aigrep_home.path());
    assert!(before.keys().any(|p| p.ends_with("index.db-wal")));

    assert_eq!(count(home.try_open()), 2);
    assert_eq!(manifest(home.fx.aigrep_home.path()), before);
}

#[test]
fn a_confirmed_open_rebuilds_from_the_stores() {
    let home = home_with_a_removed_session();
    bump(&db(&home), 1);

    let mut core = home.open_dropping(&at_stake(home.try_open())).unwrap();
    assert_eq!(core.state(), IndexState::Rebuilt);
    core.rescan(&mut |_| {}).unwrap();
    assert_eq!(found(&core, "alpha"), [pair("s2", "new")]);
}

#[test]
fn a_confirmed_open_of_the_current_format_drops_nothing() {
    // Another aigrep rebuilt it while the user was being asked.
    let home = home_with_a_removed_session();
    bump(&db(&home), 1);
    let agreed = at_stake(home.try_open());
    bump(&db(&home), -1);
    let core = home.open_dropping(&agreed).unwrap();
    assert_eq!(core.state(), IndexState::Existing);
    assert_eq!(core.removed_count().unwrap(), 1);
}

#[test]
fn a_session_that_vanished_since_the_user_agreed_is_asked_about() {
    // An index of another format.
    let home = home_with_a_removed_session();
    bump(&db(&home), 1);
    let agreed = at_stake(home.try_open());
    home.remove("new/b.txt");
    let before = manifest(home.fx.aigrep_home.path());
    let now = at_stake(home.open_dropping(&agreed));
    assert_eq!(count(home.open_dropping(&agreed)), 2);
    assert_eq!(manifest(home.fx.aigrep_home.path()), before);
    home.open_dropping(&now).unwrap();

    // One of the current format; `s1`, back in a store, is at stake no more.
    let home = home_with_a_removed_session();
    let mut core = home.open();
    let agreed = at_stake(core.check_rebuild());
    home.write("new/a.txt", &[("s1", "alpha")]);
    home.remove("new/b.txt");
    let now = at_stake(core.rebuild_dropping(&agreed, &mut |_| {}));
    assert_eq!(found(&core, "alpha").len(), 2);
    core.rebuild_dropping(&now, &mut |_| {}).unwrap();
    assert_eq!(found(&core, "alpha"), [pair("s1", "new")]);
}

#[test]
fn agreeing_to_lose_sessions_is_not_agreeing_to_lose_an_index_damaged_since() {
    let home = home_with_a_removed_session();
    bump(&db(&home), 1);
    let agreed = at_stake(home.try_open());
    fs::write(db(&home), "damaged since").unwrap();
    assert!(matches!(
        at_stake(home.open_dropping(&agreed)),
        AtStake::Unreadable(_)
    ));
}

#[test]
fn an_empty_index_file_is_a_first_run() {
    let home = LinesHome::new();
    fs::write(db(&home), "").unwrap();
    assert_eq!(home.open().state(), IndexState::Created);
}

#[test]
fn another_format_without_removed_sessions_rebuilds_silently() {
    let home = LinesHome::new();
    home.write("new/a.txt", &[("s1", "alpha")]);
    home.open().rescan(&mut |_| {}).unwrap();
    bump(&db(&home), NEXT_SCHEMA);

    assert_eq!(home.open().state(), IndexState::Rebuilt);
}

#[test]
fn a_format_older_than_removed_sessions_rebuilds_silently() {
    let home = LinesHome::new();
    let old = Connection::open(db(&home)).unwrap();
    old.execute_batch("CREATE TABLE sessions (id INTEGER PRIMARY KEY, sid TEXT);")
        .unwrap();
    old.pragma_update(None, "user_version", 6 * NEXT_SCHEMA + 5)
        .unwrap();
    drop(old);
    assert_eq!(home.open().state(), IndexState::Rebuilt);
}

#[test]
fn an_index_that_cannot_be_read_is_never_taken_for_one_without_removed_sessions() {
    let garbage = |from: u64| {
        move |db: &Path| {
            let mut bytes = fs::read(db).unwrap();
            bytes[from as usize..].fill(0xA5);
            fs::write(db, bytes).unwrap();
        }
    };
    let all = garbage(0);
    let body = garbage(100);
    let body_of_another_format = |db: &Path| {
        bump(db, 1);
        garbage(100)(db);
    };
    let breaks: [&dyn Fn(&Path); 3] = [&all, &body, &body_of_another_format];
    for (i, damage) in breaks.into_iter().enumerate() {
        let home = home_with_a_removed_session();
        damage(&db(&home));
        let before = manifest(home.fx.aigrep_home.path());

        let why = at_stake(home.try_open());
        assert!(matches!(why, AtStake::Unreadable(_)), "{i}: {why:?}");
        assert_eq!(manifest(home.fx.aigrep_home.path()), before, "{i}");

        let core = home.open_dropping(&why).unwrap();
        assert_eq!(core.state(), IndexState::StartedOver, "{i}");
    }
}

#[test]
fn rebuild_refuses_to_drop_removed_sessions_unless_told_to() {
    let home = home_with_a_removed_session();
    let mut core = home.open();
    let agreed = at_stake(core.rebuild(&mut |_| {}));
    assert_eq!(found(&core, "alpha").len(), 2);

    core.rebuild_dropping(&agreed, &mut |_| {}).unwrap();
    assert_eq!(found(&core, "alpha"), [pair("s2", "new")]);
}

#[test]
fn rebuild_counts_sessions_removed_since_the_last_rescan() {
    let home = LinesHome::new();
    home.write("new/a.txt", &[("s1", "alpha")]);
    let mut core = home.open();
    core.rescan(&mut |_| {}).unwrap();
    home.remove("new/a.txt");

    assert_eq!(count(core.rebuild(&mut |_| {})), 1);
    assert_eq!(found(&core, "alpha"), [pair("s1", "new")]);
}

#[test]
fn export_writes_every_removed_session_of_another_format() {
    let home = home_with_a_removed_session();
    bump(&db(&home), NEXT_SCHEMA);
    let before = manifest(home.fx.aigrep_home.path());
    let out = home.fx.home.path().join("new folder/export");

    let files = export(&home.fx.env(), home.try_open(), &out);

    assert_eq!(files, [out.join("2026-11-01 no-project aid s1.md")]);
    let text = fs::read_to_string(&files[0]).unwrap();
    assert!(
        text.starts_with("---\nharness: \"aid\"\nsession: \"s1\"\n"),
        "{text}"
    );
    assert!(text.contains("## you\n\nalpha\n"), "{text}");
    assert_eq!(read_dir(&out).len(), 1);
    assert_eq!(manifest(home.fx.aigrep_home.path()), before);
}

#[test]
fn exports_never_share_a_name_nor_overwrite_a_file() {
    let home = LinesHome::new();
    // The file name holds the first 8 characters of the id.
    home.write(
        "new/a.txt",
        &[("same-id-1", "alpha"), ("same-id-2", "bravo")],
    );
    let mut core = home.open();
    core.rescan(&mut |_| {}).unwrap();
    home.remove("new/a.txt");
    core.rescan(&mut |_| {}).unwrap();
    let out = tempfile::TempDir::new().unwrap();
    let mine = out.path().join("2026-11-01 no-project aid same-id-.md");
    fs::write(&mine, "mine").unwrap();

    // With the index still open, its last commits in the WAL.
    let files = export(&home.fx.env(), core.check_rebuild(), out.path());

    assert_eq!(files.len(), 2);
    assert_eq!(fs::read_to_string(&mine).unwrap(), "mine");
    let all = read_dir(out.path());
    assert_eq!(all.len(), 3);
    for word in ["alpha", "bravo"] {
        assert_eq!(all.iter().filter(|(_, t)| t.contains(word)).count(), 1);
    }
}

/// Holds only what counting and exporting may read, as `SCHEMA_VERSION`'s comment lists it.
const STABLE: &str = "
CREATE TABLE sessions (id INTEGER PRIMARY KEY, harness TEXT, sid TEXT, project TEXT, branch TEXT,
    models TEXT, started INTEGER, updated INTEGER, removed INTEGER, visible INTEGER,
    source_path TEXT);
CREATE TABLE store_files (harness TEXT, path TEXT, mtime INTEGER, size INTEGER,
    beside INTEGER);
CREATE TABLE messages (session INTEGER, idx INTEGER, role TEXT, ts INTEGER, text TEXT, lang TEXT,
    files TEXT, truncated INTEGER DEFAULT 0);
INSERT INTO sessions VALUES
    (1, 'cla', 'gone', '/tmp/demo', 'main', '[\"opus\"]', 1793534400000, 1793534400000, 1, 1,
     '/no/such/gone.jsonl'),
    (2, 'cla', 'here', NULL, NULL, '[]', 1793534400000, 1793534400000, 0, 1, '/'),
    (3, 'cla', 'vanished', NULL, NULL, '[]', 1793534400000, 1793534400000, 0, 1,
     '/no/such/vanished.jsonl');
INSERT INTO messages (session, idx, role, ts, text, lang, files) VALUES
    (1, 1, 'code', NULL, 'let x = 1;', 'rust', '[\"src/a.rs\"]'),
    (1, 2, 'tool', NULL, 'Read src/a.rs', NULL, '[]'),
    (1, 3, 'shell', NULL, 'ls' || char(10) || 'a.rs', NULL, '[]'),
    (1, 0, 'user', 1793534400000,
     'use ghp_bY6eNZV0oEhTzxePtzPeV0RFSWNAO9kndyTZ please', NULL, '[]'),
    (3, 0, 'user', 1793534400000, 'still here', NULL, '[]');
";

#[test]
fn a_long_project_folder_name_still_exports() {
    let home = LinesHome::new();
    let old = Connection::open(db(&home)).unwrap();
    old.execute_batch(STABLE).unwrap();
    old.execute(
        "UPDATE sessions SET project = ?1",
        [format!("/tmp/{}", "é".repeat(127))],
    )
    .unwrap();
    old.pragma_update(None, "user_version", 9 * NEXT_SCHEMA)
        .unwrap();
    drop(old);
    let out = tempfile::TempDir::new().unwrap();
    let files = export(&home.fx.env(), home.try_open(), out.path());
    assert!(files[0].is_file());
}

#[test]
fn counting_and_exporting_read_only_the_stable_columns_and_redact_again() {
    let home = LinesHome::new();
    let old = Connection::open(db(&home)).unwrap();
    old.execute_batch(STABLE).unwrap();
    old.pragma_update(None, "user_version", 9 * NEXT_SCHEMA)
        .unwrap();
    drop(old);

    assert_eq!(count(home.try_open()), 2);
    let out = tempfile::TempDir::new().unwrap();
    let files = export(&home.fx.env(), home.try_open(), out.path());
    let text = fs::read_to_string(&files[0]).unwrap();
    assert_eq!(files.len(), 2);
    assert!(fs::read_to_string(&files[1])
        .unwrap()
        .contains("still here"));
    for part in [
        "project: \"/tmp/demo\"\nmodel: \"opus\"\nbranch: \"main\"\n",
        aigrep_core::REDACTION_MARK,
        "`src/a.rs`\n\n```rust\nlet x = 1;\n```\n",
        "`Read src/a.rs`\n",
        "$ ls\na.rs\n",
    ] {
        assert!(text.contains(part), "no {part:?} in {text}");
    }
    assert!(!text.contains("bY6eNZV0oEhTzxePtzPeV0RFSWNAO9kndyTZ"));
    assert!(text.find("please") < text.find("let x"), "in message order");
}

/// Exports the session `gone` of a [`STABLE`] index, whose messages are these: role, text, files,
/// and whether the index cut the text.
fn exported_messages(messages: &[(&str, &str, &str, bool)]) -> String {
    let home = LinesHome::new();
    let old = Connection::open(db(&home)).unwrap();
    old.execute_batch(STABLE).unwrap();
    old.execute_batch("DELETE FROM messages").unwrap();
    for (idx, (role, text, files, cut)) in messages.iter().enumerate() {
        old.execute(
            "INSERT INTO messages VALUES (1, ?1, ?2, NULL, ?3, NULL, ?4, ?5)",
            (idx as i64, role, text, files, cut),
        )
        .unwrap();
    }
    old.pragma_update(None, "user_version", 9 * NEXT_SCHEMA)
        .unwrap();
    drop(old);
    let out = tempfile::TempDir::new().unwrap();
    let files = export(&home.fx.env(), home.try_open(), out.path());
    let text = fs::read_to_string(&files[0]).unwrap();
    let (_, body) = text.split_once("\n## ").unwrap();
    format!("## {body}")
}

#[test]
fn an_export_before_a_rebuild_keeps_whole_tool_messages() {
    let output = "Bash cat notes.md\n\n# Notes\n```sh\nls `pwd`\n```\n  indented\n\
                  token ghp_bY6eNZV0oEhTzxePtzPeV0RFSWNAO9kndyTZ";
    let text = exported_messages(&[
        ("tool", output, "[]", false),
        ("tool", "Read `a` file", "[]", false),
        ("tool", "Edit b.rs", r#"["src/a.rs", "b.rs"]"#, false),
        ("agent", "done", "[]", false),
    ]);
    let expected = "\
## tool

````
Bash cat notes.md

# Notes
```sh
ls `pwd`
```
  indented
token ghp_…████████
````

## tool

```
Read `a` file
```

## tool

`src/a.rs`

`Edit b.rs`

## claude

done
";
    assert_eq!(text, expected);
}

#[test]
fn a_fence_left_open_does_not_swallow_the_messages_after_it() {
    let text = exported_messages(&[
        ("agent", "look:\n````rs\n```\nlet x = 1;", "[]", false),
        ("agent", "- item\n  ~~~\n  code", "[]", false),
        ("agent", "```\nclosed\n```", "[]", false),
        ("agent", "``` is `inline` here", "[]", false),
        ("user", "next", "[]", false),
    ]);
    let expected = "\
## claude

look:
````rs
```
let x = 1;
````

## claude

- item
  ~~~
  code

## claude

```
closed
```

## claude

``` is `inline` here

## you

next
";
    assert_eq!(text, expected);
}

/// A fence in a list ends with the list, which the next message's heading ends. Taken for one that
/// is still open, it would be "closed" by a line that opens another.
#[test]
fn a_fence_in_a_list_is_left_as_it_is() {
    for text in [
        "1. ```\n   mine\n   ```\nthen",
        "- ```sh\n  npm i\n  ```\n- done",
        "- item\n\n  ~~~\n  code",
        "- item\ngoes on\n  ```\n  code\n  ```\nthen",
    ] {
        let exported = exported_messages(&[("agent", text, "[]", false)]);
        assert_eq!(exported, format!("## claude\n\n{text}\n"));
    }
    // Not in a list: these do stay open.
    for text in [
        "- item\n\nthen\n```\ncode",
        "- - -\n  ```\ncode",
        "a\r```\rcode",
    ] {
        let exported = exported_messages(&[("agent", text, "[]", false)]);
        assert!(exported.ends_with("```\n"), "{exported:?}");
    }
}

#[test]
fn an_export_before_a_rebuild_redacts_the_language_and_the_path_of_code() {
    let text = "ghp_bY6eNZV0oEhTzxePtzPeV0RFSWNAO9kndyTZ";
    let home = LinesHome::new();
    let old = Connection::open(db(&home)).unwrap();
    old.execute_batch(STABLE).unwrap();
    old.execute(
        "UPDATE messages SET lang = ?1, files = ?2 WHERE role = 'code'",
        (
            format!("export GH={text}"),
            format!("[\"/tmp/{text}/a.rs\"]"),
        ),
    )
    .unwrap();
    old.pragma_update(None, "user_version", 9 * NEXT_SCHEMA)
        .unwrap();
    drop(old);
    let out = tempfile::TempDir::new().unwrap();
    let files = export(&home.fx.env(), home.try_open(), out.path());
    let exported = fs::read_to_string(&files[0]).unwrap();
    assert!(!exported.contains(text), "{exported}");
    assert!(exported.contains("```export GH=ghp_…"), "{exported}");
    assert!(exported.contains("let x = 1;"), "{exported}");
}

#[test]
fn an_export_before_a_rebuild_says_which_messages_the_index_cut() {
    let note = "*… truncated · the index holds only the start of this message*\n";
    let text = exported_messages(&[
        ("tool", "Read a.rs\nfn a", "[]", true),
        ("agent", "see\n```\nfn a", "[]", true),
        ("shell", "ls\na.rs", "[]", false),
    ]);
    let expected = format!(
        "## tool\n\n```\nRead a.rs\nfn a\n```\n\n{note}\n\
         ## claude\n\nsee\n```\nfn a\n```\n\n{note}\n\
         ## shell\n\n```sh\n$ ls\na.rs\n```\n"
    );
    assert_eq!(text, expected);
}

#[test]
fn a_message_too_long_for_the_index_is_said_to_be_cut() {
    let home = LinesHome::new();
    home.write(
        "new/a.txt",
        &[("s1", &"word ".repeat(20_000)), ("s1", "short")],
    );
    let mut core = home.open();
    core.rescan(&mut |_| {}).unwrap();
    home.remove("new/a.txt");
    let out = tempfile::TempDir::new().unwrap();
    let files = export(&home.fx.env(), core.check_rebuild(), out.path());
    let text = fs::read_to_string(&files[0]).unwrap();
    assert_eq!(text.matches("… truncated").count(), 1);
}

#[test]
fn a_refused_index_says_what_a_rebuild_drops_and_reads_again() {
    let home = LinesHome::new();
    let old = Connection::open(db(&home)).unwrap();
    old.execute_batch(STABLE).unwrap();
    // `here` has two copies; `later-than-all`, the session updated last, vanished.
    old.execute_batch(
        "INSERT INTO sessions VALUES
            (4, 'cla', 'here', NULL, NULL, '[]', 1793534400000, 1793534400000, 0, 0, '/'),
            (5, 'cdx', 'x1', NULL, NULL, '[]', 1793534400000, 1793534400000, 1, 1, '/no/x1'),
            (6, 'cdx', 'x2', NULL, NULL, '[]', 1793534400000, 1793534400000, 0, 1, '/no/x2'),
            (7, 'cdx', 'later-than-all', '/tmp/api', NULL, '[]', 1793534400000, 1793707200000,
             0, 1, '/no/later');",
    )
    .unwrap();
    old.pragma_update(None, "user_version", 9 * NEXT_SCHEMA)
        .unwrap();
    drop(old);
    let before = manifest(home.fx.aigrep_home.path());

    let at_stake = dropped(home.try_open());

    assert_eq!(
        at_stake.by_harness,
        [(HarnessId::Cdx, 3), (HarnessId::Cla, 2)]
    );
    assert_eq!(at_stake.others, 1);
    assert_eq!(
        at_stake.file_name.as_deref(),
        Some("2026-11-03 api cdx later-th.md")
    );
    assert_eq!(manifest(home.fx.aigrep_home.path()), before);
}

#[test]
fn an_export_says_which_file_it_cannot_write() {
    let home = home_with_a_removed_session();
    let out = home.fx.home.path().join("a file");
    fs::write(&out, "").unwrap();
    let dropped = dropped(home.open().check_rebuild());
    match Aigrep::export_dropped(&home.fx.env(), &dropped, &out, &mut |_| {}) {
        Err(Error::CantWrite { path, .. }) => assert_eq!(path, out),
        other => panic!("{other:?}"),
    }
}

/// Each session indexed from the store file named, in an index of another format since.
fn home_of_another_format(files: &[(&str, &str)]) -> LinesHome {
    let home = LinesHome::new();
    for (file, id) in files {
        home.write(file, &[(id, "alpha")]);
    }
    home.open().rescan(&mut |_| {}).unwrap();
    bump(&db(&home), 1);
    home
}

/// Turns the index into one of schema 6, which had no removed sessions.
fn before_removed_sessions(db: &Path) {
    let conn = Connection::open(db).unwrap();
    conn.execute_batch(
        "DROP INDEX sessions_removed;
         ALTER TABLE sessions DROP COLUMN removed;
         ALTER TABLE store_files DROP COLUMN gone;
         ALTER TABLE store_files DROP COLUMN lost;
         ALTER TABLE store_files DROP COLUMN beside;",
    )
    .unwrap();
    conn.pragma_update(None, "user_version", 6 * NEXT_SCHEMA)
        .unwrap();
}

#[test]
fn sessions_whose_store_file_vanished_since_the_last_rescan_count_and_export_too() {
    let home = home_with_a_removed_session();
    bump(&db(&home), 1);
    home.remove("new/b.txt");
    let before = manifest(home.fx.aigrep_home.path());

    assert_eq!(count(home.try_open()), 2);
    let out = tempfile::TempDir::new().unwrap();
    let files = export(&home.fx.env(), home.try_open(), out.path());
    assert_eq!(files.len(), 2);
    assert_eq!(manifest(home.fx.aigrep_home.path()), before);
}

#[test]
fn an_index_older_than_removed_sessions_is_refused_over_vanished_ones() {
    let home = LinesHome::new();
    home.write("new/a.txt", &[("s1", "alpha")]);
    home.write("new/b.txt", &[("s2", "bravo")]);
    home.open().rescan(&mut |_| {}).unwrap();
    before_removed_sessions(&db(&home));
    home.remove("new/a.txt");
    let before = manifest(home.fx.aigrep_home.path());

    assert_eq!(count(home.try_open()), 1);
    let out = tempfile::TempDir::new().unwrap();
    let files = export(&home.fx.env(), home.try_open(), out.path());
    assert_eq!(files.len(), 1);
    assert!(fs::read_to_string(&files[0]).unwrap().contains("alpha"));
    assert_eq!(manifest(home.fx.aigrep_home.path()), before);

    // Damaged, nobody can tell.
    let mut bytes = fs::read(db(&home)).unwrap();
    bytes[100..].fill(0xA5);
    fs::write(db(&home), bytes).unwrap();
    assert!(matches!(at_stake(home.try_open()), AtStake::Unreadable(_)));
}

#[test]
fn a_session_with_another_copy_in_a_store_is_not_at_stake() {
    let home = home_of_another_format(&[("new/a.txt", "s1"), ("old/a.txt", "s1")]);
    home.remove("new/a.txt");
    assert_eq!(home.open().state(), IndexState::Rebuilt);
}

#[test]
fn a_session_moved_to_another_store_file_is_not_at_stake() {
    // To a file the index doesn't know, then into one it does.
    for to in ["old/moved.txt", "new/b.txt"] {
        let home = home_of_another_format(&[("new/a.txt", "s1"), ("new/b.txt", "s2")]);
        home.remove("new/a.txt");
        home.write(to, &[("s2", "alpha"), ("s1", "alpha")]);
        let stores = manifest(&home.path(""));
        assert_eq!(home.open().state(), IndexState::Rebuilt, "{to}");
        assert_eq!(manifest(&home.path("")), stores);
    }
}

#[test]
fn a_vanished_session_with_several_copies_counts_and_exports_once() {
    let home = home_of_another_format(&[("new/a.txt", "s1"), ("old/a.txt", "s1")]);
    home.remove("new/a.txt");
    home.remove("old/a.txt");
    assert_eq!(count(home.try_open()), 1);
    let out = tempfile::TempDir::new().unwrap();
    let files = export(&home.fx.env(), home.try_open(), out.path());
    assert_eq!(files.len(), 1);
}

#[test]
fn under_removed_delete_vanished_sessions_are_not_at_stake() {
    // The next rescan would drop them without asking: the user asked for a mirror.
    let home = home_of_another_format(&[("new/a.txt", "s1")]);
    home.config("[index]\nremoved = \"delete\"\n");
    home.remove("new/a.txt");
    assert_eq!(home.open().state(), IndexState::Rebuilt);
}

#[test]
fn a_rebuild_adds_vanished_sessions_to_the_ones_already_marked() {
    let home = home_with_a_removed_session();
    let mut core = home.open();
    home.remove("new/b.txt");
    assert_eq!(count(core.rebuild(&mut |_| {})), 2);
    let out = tempfile::TempDir::new().unwrap();
    let files = export(&home.fx.env(), core.check_rebuild(), out.path());
    assert_eq!(files.len(), 2);
}

#[test]
fn no_session_of_any_harness_is_at_stake_while_its_store_file_is_there() {
    let fx = Fixture::all();
    Aigrep::open(fx.env()).unwrap().rescan(&mut |_| {}).unwrap();
    let index = fx.aigrep_home.path().join("index.db");
    bump(&index, 1);
    let stores = manifest(fx.home.path());
    assert_eq!(Aigrep::open(fx.env()).unwrap().state(), IndexState::Rebuilt);
    assert_eq!(manifest(fx.home.path()), stores);
}

#[test]
fn a_codex_session_archived_since_the_last_rescan_is_not_at_stake() {
    let fx = Fixture::empty();
    let codex = fx.home.path().join(".codex");
    let live = codex.join("sessions/2026/11/01");
    fs::create_dir_all(&live).unwrap();
    fs::create_dir_all(codex.join("archived_sessions")).unwrap();
    let name = "rollout-2026-11-01T10-00-00-33333333-3333-4333-8333-333333333333.jsonl";
    fs::write(
        live.join(name),
        concat!(
            r#"{"timestamp":"2026-11-01T10:00:00Z","type":"session_meta","payload":{"id":"33333333-3333-4333-8333-333333333333","timestamp":"2026-11-01T10:00:00Z","cwd":"/tmp/demo"}}"#,
            "\n",
            r#"{"timestamp":"2026-11-01T10:00:01Z","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"alpha"}]}}"#,
            "\n",
        ),
    )
    .unwrap();
    let mut core = Aigrep::open(fx.env()).unwrap();
    core.rescan(&mut |_| {}).unwrap();
    assert_eq!(core.stats().unwrap().sessions, 1);
    drop(core);
    bump(&fx.aigrep_home.path().join("index.db"), 1);

    let archived = codex.join("archived_sessions").join(name);
    fs::rename(live.join(name), &archived).unwrap();
    assert_eq!(Aigrep::open(fx.env()).unwrap().state(), IndexState::Rebuilt);
}

#[test]
fn sessions_outside_the_project_roots_are_not_at_stake() {
    let fx = Fixture::empty();
    let history = fx.home.path().join("code/app/.aider.chat.history.md");
    fs::create_dir_all(history.parent().unwrap()).unwrap();
    fs::write(
        &history,
        "\n# aider chat started at 2026-11-01 10:00:00\n\n#### alpha\n\nan answer\n",
    )
    .unwrap();
    let mut core = Aigrep::open(fx.env()).unwrap();
    core.rescan(&mut |_| {}).unwrap();
    assert_eq!(core.stats().unwrap().sessions, 1);
    drop(core);
    bump(&fx.aigrep_home.path().join("index.db"), 1);
    fs::write(
        fx.aigrep_home.path().join("config.toml"),
        "project_roots = [\"elsewhere\"]\n",
    )
    .unwrap();
    assert_eq!(Aigrep::open(fx.env()).unwrap().state(), IndexState::Rebuilt);
}

#[test]
fn a_session_cut_from_a_store_file_that_is_still_there_is_at_stake() {
    let home = home_of_another_format(&[("new/a.txt", "s1"), ("new/b.txt", "s2")]);
    home.write("new/b.txt", &[("s3", "alpha")]);
    let before = manifest(home.fx.aigrep_home.path());
    assert_eq!(count(home.try_open()), 1);
    assert_eq!(manifest(home.fx.aigrep_home.path()), before);

    // Another store file has it by now.
    home.write("old/c.txt", &[("s2", "alpha")]);
    assert_eq!(home.open().state(), IndexState::Rebuilt);
}

#[test]
fn a_store_file_that_changed_without_losing_a_session_is_not_at_stake() {
    let home = home_of_another_format(&[("new/a.txt", "s1")]);
    home.write(
        "new/a.txt",
        &[("s1", "alpha"), ("s1", "more"), ("s2", "new")],
    );
    assert_eq!(home.open().state(), IndexState::Rebuilt);
}

#[test]
fn a_rebuild_counts_a_session_cut_while_others_are_already_marked() {
    let home = home_with_a_removed_session();
    home.write("new/b.txt", &[("s2", "alpha"), ("s3", "alpha")]);
    let mut core = home.open();
    core.rescan(&mut |_| {}).unwrap();
    home.write("new/b.txt", &[("s2", "alpha")]);
    assert_eq!(count(core.check_rebuild()), 2);
}

#[cfg(unix)]
#[test]
fn sessions_a_rebuild_could_not_read_again_are_at_stake_under_delete_too() {
    use std::os::unix::fs::PermissionsExt;
    let chmod = |path: &Path, mode| {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    };
    for config in ["", "[index]\nremoved = \"delete\"\n"] {
        // The store file, then the folder it is in: listable no more, and closed.
        for (path, mode, after) in [
            ("new/a.txt", 0, 0o644),
            ("new", 0o311, 0o755),
            ("new", 0, 0o755),
        ] {
            let home = LinesHome::new();
            home.config(config);
            home.write("new/a.txt", &[("s1", "alpha")]);
            let mut core = home.open();
            core.rescan(&mut |_| {}).unwrap();
            chmod(&home.path(path), mode);
            let current = count(core.check_rebuild());
            drop(core);
            bump(&db(&home), 1);
            let other = home.try_open().map(drop);
            chmod(&home.path(path), after);
            assert_eq!(current, 1, "{path} {mode:o}");
            let other = dropped(other);
            assert_eq!((other.count(), other.unreadable), (1, 1), "{path} {mode:o}");
            // Nothing is at stake once it can be read.
            assert_eq!(home.open().state(), IndexState::Rebuilt);
        }
    }
}
