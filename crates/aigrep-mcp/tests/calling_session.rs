//! The calling session is left out of `search_sessions` and `sessions_for_file`: its id comes
//! from the call's `_meta` first, else from the environment the server was spawned with.

mod common;

use common::{Fixture, TestServer, Output, TestClock};
use serde_json::{json, Value};

const S1: &str = "11111111-1111-4111-8111-111111111111";
const CDX: &str = "0193a1b2-c3d4-7e5f-8a9b-00000000000b";
const QWN: &str = "a0a0a0a0-0000-4000-8000-000000000001";

fn ids(out: &Output) -> Vec<String> {
    out.structured["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["session"].as_str().unwrap().to_string())
        .collect()
}

/// A server on `codes`' fixtures, spawned with `vars`, called by a client named `client`.
async fn harness(codes: &[&str], vars: &[(&str, &str)], client: &str) -> TestServer {
    let fixture = Fixture::of(codes);
    let env = fixture.env_with(vars);
    let mut h = TestServer::connect_to(fixture, TestClock::new(), client, move |_, clock| {
        aigrep_mcp::Server::new(env, clock)
    })
    .await;
    h.wait_for_startup_rescan().await;
    h
}

/// `search_sessions` listing every Session (no text, 50 a page), called with `meta`.
async fn listed(h: &TestServer, meta: Value) -> Output {
    let result = h
        .call_with_meta("search_sessions", json!({ "limit": 50 }), meta)
        .await;
    assert_ne!(result.is_error, Some(true), "{}", common::text_of(&result));
    Output {
        text: common::text_of(&result),
        structured: result.structured_content.unwrap(),
    }
}

#[tokio::test]
async fn a_meta_thread_id_leaves_that_codex_session_out_of_a_search_totals_included() {
    let h = harness(&["cla", "cdx"], &[], "codex-mcp-client").await;
    let all = listed(&h, Value::Null).await;
    let cdx = format!("cdx:{CDX}");
    assert!(ids(&all).contains(&cdx), "{:?}", ids(&all));

    let out = listed(&h, json!({ "threadId": CDX })).await;

    assert!(!ids(&out).contains(&cdx), "{:?}", ids(&out));
    assert_eq!(ids(&out).len(), ids(&all).len() - 1);
    assert_eq!(
        out.structured["total"].as_u64(),
        all.structured["total"].as_u64().map(|t| t - 1)
    );
}

#[tokio::test]
async fn an_environment_session_id_leaves_that_session_out_of_both_list_tools() {
    let h = harness(&["cla"], &[("CLAUDE_CODE_SESSION_ID", S1)], "claude-code").await;
    let cla = format!("cla:{S1}");

    let found = listed(&h, Value::Null).await;
    assert!(!ids(&found).contains(&cla), "{:?}", ids(&found));
    assert_eq!(found.structured["total"], 2, "{:#}", found.structured);

    let touched = h
        .call_ok(
            "sessions_for_file",
            json!({ "path": "/tmp/demo/src/client.rs" }),
        )
        .await;
    assert_eq!(touched.structured["total"], 0, "{:#}", touched.structured);
    assert_eq!(touched.text, "No Session touched /tmp/demo/src/client.rs.");
}

#[tokio::test]
async fn a_meta_id_wins_over_the_environment() {
    let h = harness(
        &["cla", "cdx"],
        &[("CLAUDE_CODE_SESSION_ID", S1)],
        "codex-mcp-client",
    )
    .await;

    let out = listed(&h, json!({ "threadId": CDX })).await;

    assert!(ids(&out).contains(&format!("cla:{S1}")), "{:?}", ids(&out));
    assert!(
        !ids(&out).contains(&format!("cdx:{CDX}")),
        "{:?}",
        ids(&out)
    );
}

#[tokio::test]
async fn of_several_environment_ids_the_one_of_the_client_harness_is_used() {
    let vars = [
        ("CLAUDE_CODE_SESSION_ID", S1),
        ("QWEN_CODE_SESSION_ID", QWN),
    ];
    let (cla, qwn) = (format!("cla:{S1}"), format!("qwn:{QWN}"));

    let h = harness(&["cla", "qwn"], &vars, "qwen-code-mcp-client").await;
    let out = listed(&h, Value::Null).await;
    assert!(ids(&out).contains(&cla), "{:?}", ids(&out));
    assert!(!ids(&out).contains(&qwn), "{:?}", ids(&out));

    let h = harness(&["cla", "qwn"], &vars, "test-client").await;
    let out = listed(&h, Value::Null).await;
    assert!(!ids(&out).contains(&cla), "{:?}", ids(&out));
    assert!(!ids(&out).contains(&qwn), "{:?}", ids(&out));
}

#[tokio::test]
async fn a_missing_empty_malformed_or_unknown_id_changes_nothing() {
    let h = harness(
        &["cla", "cdx"],
        &[
            ("AGENT_SESSION_ID", ""),
            ("COPILOT_AGENT_SESSION_ID", "nope"),
        ],
        "test-client",
    )
    .await;
    let all = listed(&h, Value::Null).await;
    assert_eq!(all.structured["total"], 7, "{:#}", all.structured);

    for meta in [
        json!({ "threadId": "" }),
        json!({ "threadId": 42 }),
        json!({ "threadId": null }),
        json!({ "ai.opencode/sessionID": ["x"] }),
        json!({ "vscode.conversationId": "not-a-session" }),
        json!({ "threadId": "cdx:not-a-session" }),
    ] {
        let out = listed(&h, meta.clone()).await;
        assert_eq!(ids(&out), ids(&all), "with _meta {meta}");
        assert_eq!(out.structured["total"], 7, "with _meta {meta}");
    }
}

#[tokio::test]
async fn read_session_still_reads_the_calling_session() {
    let h = harness(&["cla"], &[("CLAUDE_CODE_SESSION_ID", S1)], "claude-code").await;
    let session = format!("cla:{S1}");

    let result = h.call("read_session", json!({ "session": session })).await;

    assert_ne!(result.is_error, Some(true), "{}", common::text_of(&result));
    assert_eq!(
        result.structured_content.unwrap()["session"]["session"],
        session
    );
}
