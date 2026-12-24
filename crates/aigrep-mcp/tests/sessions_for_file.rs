//! `sessions_for_file`: the Sessions that touched a file, newest first, as `aigrep --file`
//! lists them.

mod common;

use common::{Fixture, TestClock, TestServer, PLANTED_SECRETS, VAULT};
use serde_json::json;

const S1: &str = "11111111-1111-4111-8111-111111111111";

#[tokio::test]
async fn sessions_for_file_is_a_read_only_tool_with_an_input_and_output_schema() {
    let h = TestServer::on(Fixture::of(&["cla"])).await;
    let tool = h.tool("sessions_for_file").await;

    let a = tool.annotations.expect("annotations");
    assert_eq!(a.read_only_hint, Some(true));
    assert_eq!(a.destructive_hint, Some(false));
    assert_eq!(a.idempotent_hint, Some(true));
    assert_eq!(a.open_world_hint, Some(false));
    let input = &tool.input_schema;
    assert_eq!(input.get("required"), Some(&json!(["path"])));
    let props = &input["properties"];
    assert_eq!(props["limit"]["default"], 20);
    assert_eq!(props["limit"]["maximum"], 100);
    assert!(props.get("offset").is_some());
    assert!(tool.output_schema.is_some());
}

#[tokio::test]
async fn sessions_for_file_gives_compact_sessions_as_aigrep_file_does() {
    let h = TestServer::on(Fixture::of(&["cla"])).await;
    let out = h
        .call_ok(
            "sessions_for_file",
            json!({ "path": "/tmp/demo/src/client.rs" }),
        )
        .await;

    let s = &out.structured;
    assert!(s["indexedAt"].is_string(), "{s:#}");
    assert_eq!(s["indexing"], false);
    assert_eq!(s["path"], "/tmp/demo/src/client.rs");
    assert_eq!(s["total"], 1);
    assert_eq!(s["offset"], 0);
    assert_eq!(s["truncated"], false);
    assert_eq!(
        s["sessions"],
        json!([{
            "session": format!("cla:{S1}"),
            "harness": "cla",
            "harnessName": "Claude Code",
            "project": "/tmp/demo",
            "orphan": !std::path::Path::new("/tmp/demo").exists(),
            "title": "Fix rate limit retries",
            "branch": "main",
            "models": ["claude-opus-5-5", "claude-sonnet-5"],
            "started": "2026-11-02T14:03:00Z",
            "updated": "2026-11-02T14:09:00Z",
            "kind": "session",
            "parent": null,
            "removed": false,
            "resume": format!("claude --resume {S1}"),
            "resumeOff": null,
        }])
    );
    insta::assert_snapshot!(out.text);
}

#[tokio::test]
async fn a_relative_path_resolves_against_the_servers_current_directory() {
    let fixture = Fixture::of(&["cla"]);
    let mut h = TestServer::connect_with(fixture, TestClock::new(), "test-client", |env| {
        env.with_cwd("/tmp/demo".into())
    })
    .await;
    h.wait_for_startup_rescan().await;

    let out = h
        .call_ok(
            "sessions_for_file",
            json!({ "path": "./src/../src/client.rs" }),
        )
        .await;
    assert_eq!(out.structured["path"], "/tmp/demo/src/client.rs");
    assert_eq!(out.structured["total"], 1);

    // Resolved first, so a file of the same name in another folder is not it.
    let out = h
        .call_ok("sessions_for_file", json!({ "path": "lib/client.rs" }))
        .await;
    assert_eq!(out.structured["path"], "/tmp/demo/lib/client.rs");
    assert_eq!(out.structured["total"], 0);
    assert_eq!(out.text, "No Session touched /tmp/demo/lib/client.rs.");
}

#[tokio::test]
async fn a_tilde_path_is_under_the_home_and_synthetic_ids_print_as_references() {
    let h = TestServer::on(Fixture::of(&["aid"])).await;
    let out = h
        .call_ok(
            "sessions_for_file",
            json!({ "path": "~/code/shop/src/app.py" }),
        )
        .await;

    let home = h.fixture.home.path().display().to_string();
    assert_eq!(
        out.structured["path"],
        format!("{home}/code/shop/src/app.py")
    );
    let sessions = out.structured["sessions"].as_array().unwrap();
    assert!(!sessions.is_empty(), "{}", out.text);
    for s in sessions {
        let reference = s["session"].as_str().unwrap();
        let id = reference.strip_prefix("aid:").expect("an aider reference");
        // Aider's ids are made up by aigrep: `<8 hex>-<YYYYmmddTHHMMSS>[-n]`.
        let parts: Vec<&str> = id.split('-').collect();
        assert_eq!(parts[0].len(), 8, "{reference}");
        assert_eq!(parts[1].len(), 15, "{reference}");
        assert!(out.text.contains(reference), "{}", out.text);
    }
    assert!(out.text.starts_with(&format!("{} Session", sessions.len())));
    assert!(out.text.contains("~/code/shop/src/app.py"), "{}", out.text);
}

#[tokio::test]
async fn a_subagent_session_resumes_its_parent() {
    let fixture = Fixture::of(&["cla"]);
    let subagent = fixture.home.path().join(format!(
        ".claude/projects/-tmp-demo/{S1}/subagents/agent-a1b2c3.jsonl"
    ));
    let edit = json!({
        "parentUuid": null, "isSidechain": true, "userType": "external",
        "cwd": "/tmp/demo/.claude/worktrees/agent-a1b2c3", "sessionId": S1,
        "version": "2.1.341", "gitBranch": "worktree-agent-a1b2c3", "entrypoint": "cli",
        "timestamp": "2026-11-02T14:05:50.000Z", "uuid": "a-103", "type": "assistant",
        "agentId": "a1b2c3",
        "message": {"id": "msg_103", "type": "message", "role": "assistant",
            "model": "claude-haiku-5", "content": [{"type": "tool_use", "id": "toolu_9",
            "name": "Read", "input": {"file_path": "/tmp/demo/src/http.rs"}}]}
    });
    let mut lines = std::fs::read_to_string(&subagent).unwrap();
    lines.push_str(&format!("{edit}\n"));
    std::fs::write(&subagent, lines).unwrap();
    let h = TestServer::on(fixture).await;

    let out = h
        .call_ok(
            "sessions_for_file",
            json!({ "path": "/tmp/demo/src/http.rs" }),
        )
        .await;
    let s = &out.structured["sessions"][0];
    assert_eq!(s["session"], "cla:agent-a1b2c3");
    assert_eq!(s["kind"], "subagent");
    assert_eq!(s["parent"], format!("cla:{S1}"));
    assert_eq!(s["resume"], format!("claude --resume {S1}"));
    assert_eq!(s["resumeOff"], serde_json::Value::Null);
    assert!(
        out.text.contains(&format!(
            "↳ subagent of cla:{S1} · resume: claude --resume {S1}"
        )),
        "{}",
        out.text
    );
}

/// The cla fixture plus `n` copies of S1, the k-th dated k days after it, with id
/// `c0c0c0c0-…-00000000000k`: `n + 1` Sessions touch `/tmp/demo/src/client.rs`.
fn with_copies(n: usize) -> Fixture {
    let fixture = Fixture::of(&["cla"]);
    let dir = fixture.home.path().join(".claude/projects/-tmp-demo");
    let day = chrono::NaiveDate::from_ymd_opt(2026, 11, 2).unwrap();
    let original = std::fs::read_to_string(dir.join(format!("{S1}.jsonl"))).unwrap();
    for k in 1..=n {
        let id = format!("c0c0c0c0-c0c0-4c0c-8c0c-{k:012}");
        let copy = original.replace(S1, &id).replace(
            "2026-11-02",
            &(day + chrono::Days::new(k as u64)).to_string(),
        );
        std::fs::write(dir.join(format!("{id}.jsonl")), copy).unwrap();
    }
    fixture
}

fn ids(out: &common::Output) -> Vec<String> {
    out.structured["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["session"].as_str().unwrap().to_string())
        .collect()
}

#[tokio::test]
async fn sessions_come_newest_first_in_pages_with_a_footer_while_more_follow() {
    let h = TestServer::on(with_copies(4)).await;
    let copy = |k: usize| format!("cla:c0c0c0c0-c0c0-4c0c-8c0c-{k:012}");
    let path = "/tmp/demo/src/client.rs";

    let first = h
        .call_ok("sessions_for_file", json!({ "path": path, "limit": 2 }))
        .await;
    assert_eq!(first.structured["total"], 5);
    assert_eq!(first.structured["offset"], 0);
    assert_eq!(first.structured["truncated"], true);
    assert_eq!(ids(&first), [copy(4), copy(3)]);
    assert!(first
        .text
        .starts_with("5 Sessions touched /tmp/demo/src/client.rs, newest first:\n"));
    assert!(
        first.text.ends_with("\n3 more: call again with offset=2"),
        "{}",
        first.text
    );
    assert_eq!(first.text.lines().count(), 1 + 2 + 1);

    let last = h
        .call_ok(
            "sessions_for_file",
            json!({ "path": path, "limit": 2, "offset": 4 }),
        )
        .await;
    assert_eq!(last.structured["total"], 5);
    assert_eq!(last.structured["offset"], 4);
    assert_eq!(last.structured["truncated"], false);
    assert_eq!(ids(&last), [format!("cla:{S1}")]);
    assert!(!last.text.contains("more: call again"), "{}", last.text);

    let past = h
        .call_ok("sessions_for_file", json!({ "path": path, "offset": 9 }))
        .await;
    assert_eq!(past.structured["total"], 5);
    assert_eq!(past.structured["truncated"], false);
    assert!(ids(&past).is_empty());

    let default = h
        .call_ok("sessions_for_file", json!({ "path": path }))
        .await;
    assert_eq!(ids(&default).len(), 5);
}

#[tokio::test]
async fn a_limit_over_the_maximum_is_capped_at_100() {
    let h = TestServer::on(with_copies(101)).await;
    let out = h
        .call_ok(
            "sessions_for_file",
            json!({ "path": "/tmp/demo/src/client.rs", "limit": 500 }),
        )
        .await;
    assert_eq!(out.structured["total"], 102);
    assert_eq!(ids(&out).len(), 100);
    assert!(out.text.ends_with("2 more: call again with offset=100"));
}

#[tokio::test]
async fn sessions_for_file_leaves_the_stores_untouched() {
    let h = TestServer::start().await;
    h.call_ok("sessions_for_file", json!({ "path": "src/client.rs" }))
        .await;
    h.call_ok(
        "sessions_for_file",
        json!({ "path": "/tmp/demo/src/client.rs" }),
    )
    .await;
    h.assert_stores_unchanged();
}

#[tokio::test]
async fn planted_secrets_never_reach_a_result() {
    let fixture = Fixture::of(&["secrets"]);
    // The Session reads the .env its first Message quotes a secret from.
    fixture.append(
        VAULT,
        r#"{"parentUuid": null, "isSidechain": false, "userType": "external", "cwd": "/tmp/vault", "sessionId": "55555555-5555-4555-8555-555555555555", "version": "2.1.341", "gitBranch": "main", "entrypoint": "cli", "timestamp": "2026-11-05T10:02:00.000Z", "uuid": "a-3", "type": "assistant", "message": {"id": "msg_6", "type": "message", "role": "assistant", "model": "claude-sonnet-5", "content": [{"type": "tool_use", "id": "toolu_9", "name": "Read", "input": {"file_path": "/tmp/vault/.env"}}]}}"#,
    );
    let h = TestServer::on(fixture).await;

    let out = h
        .call_ok("sessions_for_file", json!({ "path": "/tmp/vault/.env" }))
        .await;
    assert_eq!(out.structured["total"], 1, "{}", out.text);
    let all = format!("{}\n{}", out.text, out.structured);
    assert!(all.contains("planted token"), "the title is there: {all}");
    for secret in PLANTED_SECRETS {
        assert!(!all.contains(secret), "{secret} leaked:\n{all}");
    }
}
