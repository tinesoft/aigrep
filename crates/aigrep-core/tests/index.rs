//! Seam 1: the `aigrep-core` facade keeping the index in step with the stores.

mod common;

use std::fs;
use std::path::PathBuf;

use aigrep_core::adapters::{Adapter, Sink, StoreFile};
use aigrep_core::{
    AdapterInfo, Aigrep, Env, Family, HarnessId, Message, Query, ResumeSpec, Role, Session,
    SessionKey, SessionKind, StoreDesc, Support,
};
use chrono::{TimeZone, Utc};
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

/// A two-store harness over plain text files: `<home>/fake/{new,old}/*.txt`, one `id<TAB>text`
/// message per line. The `new` store wins over `old` for a session kept in both.
struct Lines;

static LINES_INFO: AdapterInfo = AdapterInfo {
    id: HarnessId::Aid,
    name: "Lines",
    family: Family::Oss,
    support: Support::Experimental,
    stores: &[
        StoreDesc {
            id: "new",
            label: "fake/new",
            priority: 2,
            resume: ResumeSpec::Unavailable { reason: "test" },
        },
        StoreDesc {
            id: "old",
            label: "fake/old",
            priority: 1,
            resume: ResumeSpec::Unavailable { reason: "test" },
        },
    ],
};

impl Adapter for Lines {
    fn info(&self) -> &'static AdapterInfo {
        &LINES_INFO
    }

    fn discover(&self, env: &Env) -> Vec<StoreFile> {
        let mut out = vec![];
        for store in ["new", "old"] {
            let mut paths: Vec<PathBuf> = fs::read_dir(env.home().join("fake").join(store))
                .map(|rd| rd.map(|e| e.unwrap().path()).collect())
                .unwrap_or_default();
            paths.sort();
            out.extend(paths.into_iter().map(|path| StoreFile::file(path, store)));
        }
        out
    }

    fn read(&self, file: &StoreFile, _env: &Env, out: &mut dyn Sink) {
        let text = fs::read_to_string(&file.path).unwrap();
        let mut sessions: Vec<Session> = vec![];
        for line in text.lines() {
            let (id, text) = line.split_once('\t').unwrap();
            if !sessions.iter().any(|s| s.key.id == id) {
                sessions.push(session(id, file));
            }
            let s = sessions.iter_mut().find(|s| s.key.id == id).unwrap();
            s.messages.push(Message {
                idx: s.messages.len() as u32,
                role: Role::User,
                ts: None,
                model: None,
                text: text.to_string(),
                lang: None,
                files: vec![],
            });
        }
        for s in sessions {
            out.session(s);
        }
    }
}

fn session(id: &str, file: &StoreFile) -> Session {
    let at = Utc.with_ymd_and_hms(2026, 11, 1, 12, 0, 0).unwrap();
    Session {
        key: SessionKey {
            harness: HarnessId::Aid,
            id: id.to_string(),
        },
        synthetic_id: false,
        store: file.store,
        source_path: file.path.clone(),
        project: None,
        title: None,
        branch: None,
        models: vec![],
        started: at,
        updated: at,
        kind: SessionKind::Main,
        parent: None,
        forked_from: None,
        imported_from: None,
        resume_off: None,
        messages: vec![],
    }
}

static LINES: &[&dyn Adapter] = &[&Lines];

/// An empty home and index, indexed by the `Lines` adapter only.
struct LinesHome {
    fx: Fixture,
}

impl LinesHome {
    fn new() -> Self {
        let fx = Fixture::empty();
        for store in ["new", "old"] {
            fs::create_dir_all(fx.home.path().join("fake").join(store)).unwrap();
        }
        LinesHome { fx }
    }

    fn write(&self, rel: &str, lines: &[(&str, &str)]) {
        let body: String = lines.iter().map(|(id, t)| format!("{id}\t{t}\n")).collect();
        fs::write(self.fx.home.path().join("fake").join(rel), body).unwrap();
    }

    fn remove(&self, rel: &str) {
        fs::remove_file(self.fx.home.path().join("fake").join(rel)).unwrap();
    }

    fn open(&self) -> Aigrep {
        Aigrep::open_with_adapters(self.fx.env(), LINES).unwrap()
    }
}

/// (session id, store) of every session matching `text`, sorted.
fn found(core: &Aigrep, text: &str) -> Vec<(String, String)> {
    let mut out: Vec<_> = core
        .search(&Query::literal(text))
        .unwrap()
        .groups
        .iter()
        .flat_map(|g| &g.sessions)
        .map(|s| (s.session.key.id.clone(), s.session.store.clone()))
        .collect();
    out.sort();
    out
}

fn pair(id: &str, store: &str) -> (String, String) {
    (id.to_string(), store.to_string())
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
fn sessions_a_file_no_longer_emits_and_deleted_files_leave_the_index() {
    let home = LinesHome::new();
    home.write("new/a.txt", &[("s1", "alpha"), ("s2", "alpha")]);
    home.write("new/b.txt", &[("s3", "alpha")]);
    let mut core = home.open();
    core.rescan(&mut |_| {}).unwrap();
    assert_eq!(found(&core, "alpha").len(), 3);

    home.write("new/a.txt", &[("s1", "alpha")]);
    home.remove("new/b.txt");
    let summary = core.rescan(&mut |_| {}).unwrap();

    assert_eq!(summary.files_removed, 1);
    assert_eq!(summary.sessions_removed, 2);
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
