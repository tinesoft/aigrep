//! Removed Sessions: how results mark them, and what the server answers while the Index needs
//! a rebuild that would drop them (ADR 0007).

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use aigrep_core::{Aigrep, Error};
use common::{Fixture, Output, TestServer};
use serde_json::{json, Value};

const S1: &str = "cla:11111111-1111-4111-8111-111111111111";
const S2: &str = "cla:22222222-2222-4222-8222-222222222222";
const SUBAGENT: &str = "cla:agent-a1b2c3";

const S1_FILE: &str = ".claude/projects/-tmp-demo/11111111-1111-4111-8111-111111111111.jsonl";
const S2_FILE: &str = ".claude/projects/-tmp-gone/22222222-2222-4222-8222-222222222222.jsonl";
const SUBAGENT_FILE: &str = ".claude/projects/-tmp-demo/11111111-1111-4111-8111-111111111111/\
                             subagents/agent-a1b2c3.jsonl";

const OFF: &str = "removed from its store";

/// Claude Code's fixture, indexed before Claude Code deletes the store file at `path`.
fn without(path: &str) -> Fixture {
    let fx = Fixture::of(&["cla"]);
    let mut core = Aigrep::open(fx.env()).unwrap();
    core.rescan(&mut |_| {}).unwrap();
    fs::remove_file(fx.home.path().join(path)).unwrap();
    core.rescan(&mut |_| {}).unwrap();
    fx
}

fn found<'a>(out: &'a Output, session: &str) -> &'a Value {
    out.structured["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["session"] == session)
        .unwrap_or_else(|| panic!("no {session} in {:#}", out.structured))
}

fn ids(out: &Output) -> Vec<&str> {
    let sessions = out.structured["sessions"].as_array().unwrap();
    sessions
        .iter()
        .map(|s| s["session"].as_str().unwrap())
        .collect()
}

#[tokio::test]
async fn a_removed_session_is_found_and_read_marked_and_without_a_resume_command() {
    let h = TestServer::on(without(S2_FILE)).await;

    let out = h
        .call_ok("search_sessions", json!({ "text": "rate limit" }))
        .await;
    let removed = found(&out, S2);
    assert_eq!(removed["removed"], true);
    assert_eq!(removed["resume"], Value::Null);
    assert_eq!(removed["resumeOff"], OFF);
    assert!(
        out.text.contains(&format!("no resume: {OFF}")),
        "{}",
        out.text
    );
    let kept = found(&out, S1);
    assert_eq!(kept["removed"], false);
    assert!(kept["resume"].is_string());

    let read = h.call_ok("read_session", json!({ "session": S2 })).await;
    let session = &read.structured["session"];
    assert_eq!(session["removed"], true);
    assert_eq!(session["resume"], Value::Null);
    assert!(!read.structured["messages"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn a_removed_subagent_session_gives_no_resume_command_though_its_parent_has_one() {
    let h = TestServer::on(without(SUBAGENT_FILE)).await;

    let out = h
        .call_ok("search_sessions", json!({ "text": "rate limit" }))
        .await;

    let subagent = found(&out, SUBAGENT);
    assert_eq!(subagent["removed"], true);
    assert_eq!(subagent["resume"], Value::Null);
    assert_eq!(subagent["resumeOff"], OFF);
    assert!(found(&out, S1)["resume"].is_string());
}

#[tokio::test]
async fn a_subagent_session_whose_parent_is_removed_says_so() {
    let h = TestServer::on(without(S1_FILE)).await;

    let out = h
        .call_ok("search_sessions", json!({ "text": "rate limit" }))
        .await;

    let subagent = found(&out, SUBAGENT);
    assert_eq!(subagent["removed"], false);
    assert_eq!(subagent["resume"], Value::Null);
    assert_eq!(
        subagent["resumeOff"],
        "subagent · its parent session is removed"
    );
}

#[tokio::test]
async fn the_removed_filter_keeps_or_leaves_out_removed_sessions() {
    let h = TestServer::on(without(S2_FILE)).await;
    let search = |args: Value| h.call_ok("search_sessions", args);

    let every = search(json!({ "text": "rate limit" })).await;
    assert!(ids(&every).contains(&S2), "shown without the filter");
    let only = search(json!({ "text": "rate limit", "removed": true })).await;
    assert_eq!(ids(&only), [S2]);
    let none = search(json!({ "text": "rate limit", "removed": false })).await;
    assert_eq!(ids(&none), [S1, SUBAGENT]);
    // As a Facet in the text too, as in every query.
    let facet = search(json!({ "text": "rate limit removed:yes" })).await;
    assert_eq!(ids(&facet), [S2]);
    let listed = search(json!({ "removed": true })).await;
    assert_eq!(ids(&listed), [S2]);

    let hint = h
        .call_err("search_sessions", json!({ "text": "rate removed:maybe" }))
        .await;
    assert!(hint.contains("`maybe` is not yes or no"), "{hint}");
    assert!(hint.contains("model, removed)"), "{hint}");
}

/// Every file next to the Index, with its bytes.
fn index_files(fx: &Fixture) -> BTreeMap<PathBuf, Vec<u8>> {
    fs::read_dir(fx.aigrep_home.path())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_file())
        .map(|p| (p.clone(), fs::read(&p).unwrap()))
        .collect()
}

/// An Index of another format holding one removed Session.
fn guarded() -> Fixture {
    let fx = without(S2_FILE);
    rusqlite::Connection::open(fx.aigrep_home.path().join("index.db"))
        .unwrap()
        .pragma_update(None, "user_version", 7 << 20)
        .unwrap();
    fx
}

/// The error every tool gives, checked against what no error may suggest.
async fn refusal(h: &TestServer) -> String {
    let calls = [
        ("list_sources", json!({})),
        ("search_sessions", json!({ "text": "rate limit" })),
        (
            "search_sessions",
            json!({ "text": "rate limit", "mode": "semantic" }),
        ),
        ("read_session", json!({ "session": S1 })),
        (
            "sessions_for_file",
            json!({ "path": "/tmp/demo/src/client.rs" }),
        ),
    ];
    let mut errors = vec![];
    for (tool, args) in calls {
        errors.push(h.call_err(tool, args).await);
    }
    errors.dedup();
    assert_eq!(errors.len(), 1, "{errors:#?}");
    let error = errors.remove(0);
    assert!(error.contains("ask the user to run `aigrep`"), "{error}");
    assert!(!error.contains("--yes"), "{error}");
    assert!(!error.contains("--rebuild"), "{error}");
    error
}

#[tokio::test]
async fn an_index_whose_rebuild_would_drop_removed_sessions_is_refused_and_left_alone() {
    let fx = guarded();
    let before = index_files(&fx);

    let h = TestServer::on(fx).await;
    assert_eq!(h.tools().await.len(), 4, "the server runs");
    let error = refusal(&h).await;

    assert!(error.contains("1 removed Session "), "{error}");
    assert!(error.contains("export"), "{error}");
    assert!(index_files(&h.fixture) == before);
}

#[tokio::test]
async fn a_damaged_index_is_refused_the_same_way_with_nothing_to_export() {
    let fx = Fixture::of(&["cla"]);
    fs::write(fx.aigrep_home.path().join("index.db"), [b'x'; 4096]).unwrap();
    let before = index_files(&fx);

    let h = TestServer::on(fx).await;
    let error = refusal(&h).await;

    assert!(error.contains("can't be read"), "{error}");
    assert!(!error.contains("export"), "{error}");
    assert!(index_files(&h.fixture) == before);
}

#[tokio::test]
async fn once_the_user_has_settled_the_rebuild_the_next_call_answers_without_a_restart() {
    let h = TestServer::on(guarded()).await;
    refusal(&h).await;

    // What `aigrep` does once the user confirms, before it has indexed anything again.
    let Err(Error::WouldDropRemoved(agreed)) = Aigrep::open(h.fixture.env()) else {
        panic!("the index opens");
    };
    drop(Aigrep::open_dropping(h.fixture.env(), &agreed).unwrap());
    let out = h
        .call_ok("search_sessions", json!({ "text": "rate limit" }))
        .await;

    assert_eq!(ids(&out), [S1, SUBAGENT], "rescanned at once");
    assert!(out.structured["indexedAt"].is_string());
}
