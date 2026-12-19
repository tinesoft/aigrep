//! `read_session`: a Session's Messages, a page at a time.

mod common;

use common::{Fixture, TestServer};
use serde_json::json;

const S1: &str = "11111111-1111-4111-8111-111111111111";

#[tokio::test]
async fn read_session_is_a_read_only_tool_with_an_input_and_output_schema() {
    let h = TestServer::on(Fixture::of(&["cla"])).await;
    let tool = h.tool("read_session").await;

    let a = tool.annotations.expect("annotations");
    assert_eq!(a.read_only_hint, Some(true));
    assert_eq!(a.destructive_hint, Some(false));
    assert_eq!(a.idempotent_hint, Some(true));
    assert_eq!(a.open_world_hint, Some(false));
    let input = &tool.input_schema;
    assert_eq!(input.get("required"), Some(&json!(["session"])));
    let props = &input["properties"];
    assert_eq!(props["limit"]["default"], 50);
    assert_eq!(props["limit"]["maximum"], 200);
    assert_eq!(props["offset"]["default"], 0);
    assert_eq!(props["role"]["type"], "array");
    assert!(tool.output_schema.is_some());
}

#[tokio::test]
async fn read_session_gives_the_compact_session_and_its_messages() {
    let h = TestServer::on(Fixture::of(&["cla"])).await;
    let out = h
        .call_ok("read_session", json!({ "session": format!("cla:{S1}") }))
        .await;

    let s = &out.structured;
    assert!(s["indexedAt"].is_string(), "{s:#}");
    assert_eq!(s["indexing"], false);
    assert_eq!(s["session"]["session"], format!("cla:{S1}"));
    assert_eq!(s["session"]["resume"], format!("claude --resume {S1}"));
    assert_eq!(s["offset"], 0);
    assert_eq!(s["truncated"], false);
    let messages = s["messages"].as_array().unwrap();
    assert_eq!(s["messageCount"], messages.len());
    assert_eq!(
        messages[0],
        json!({
            "msgIdx": 0,
            "role": "user",
            "ts": "2026-11-02T14:03:00Z",
            "model": null,
            "text": "Why does the API client keep failing with a Rate Limit error?",
            "truncated": false,
        })
    );
    for (i, m) in messages.iter().enumerate() {
        assert_eq!(m["msgIdx"], i);
    }
    insta::assert_snapshot!(out.text);
}

#[tokio::test]
async fn messages_come_a_page_at_a_time_from_a_message_index() {
    let h = TestServer::on(Fixture::of(&["cla"])).await;
    let session = format!("cla:{S1}");

    let first = h
        .call_ok("read_session", json!({ "session": session, "limit": 3 }))
        .await;
    assert_eq!(first.structured["messageCount"], 10);
    assert_eq!(first.structured["offset"], 0);
    assert_eq!(first.structured["truncated"], true);
    assert_eq!(idxs(&first), [0, 1, 2]);
    assert!(
        first
            .text
            .ends_with("\n\nMessages 0–2 of 10; call again with offset=3"),
        "{}",
        first.text
    );

    let around = h
        .call_ok(
            "read_session",
            json!({ "session": session, "offset": 8, "limit": 3 }),
        )
        .await;
    assert_eq!(around.structured["offset"], 8);
    assert_eq!(around.structured["truncated"], false);
    assert_eq!(idxs(&around), [8, 9]);
    assert!(!around.text.contains("call again"), "{}", around.text);

    let past = h
        .call_ok("read_session", json!({ "session": session, "offset": 50 }))
        .await;
    assert_eq!(past.structured["truncated"], false);
    assert!(idxs(&past).is_empty());
    assert!(past
        .text
        .ends_with("No Messages from offset=50 (10 in all)."));
}

#[tokio::test]
async fn a_role_filter_keeps_only_those_roles_and_pages_over_them() {
    let h = TestServer::on(Fixture::of(&["cla"])).await;
    let out = h
        .call_ok(
            "read_session",
            json!({ "session": format!("cla:{S1}"), "role": ["user", "shell"], "limit": 2 }),
        )
        .await;
    assert_eq!(idxs(&out), [0, 7]);
    assert_eq!(out.structured["messageCount"], 10);
    assert_eq!(out.structured["truncated"], true);
    assert!(out
        .text
        .ends_with("Messages 0–7 of 10; call again with offset=8"));

    let next = h
        .call_ok(
            "read_session",
            json!({ "session": format!("cla:{S1}"), "role": ["user", "shell"], "offset": 8 }),
        )
        .await;
    assert_eq!(idxs(&next), [8, 9]);
    assert_eq!(next.structured["truncated"], false);
}

#[tokio::test]
async fn roles_and_harness_codes_are_read_whatever_their_case() {
    let h = TestServer::on(Fixture::of(&["cla"])).await;
    let out = h
        .call_ok(
            "read_session",
            json!({ "session": format!("CLA:{S1}"), "role": ["User", "SHELL"], "limit": 2 }),
        )
        .await;
    assert_eq!(idxs(&out), [0, 7]);
    assert_eq!(out.structured["session"]["session"], format!("cla:{S1}"));
}

#[tokio::test]
async fn msg_idx_is_the_index_a_search_hit_gives() {
    let h = TestServer::on(Fixture::of(&["cla"])).await;
    let core = aigrep_core::Aigrep::open(h.fixture.env().configured()).unwrap();
    let query = aigrep_core::Query::new("backoff", aigrep_core::MatchMode::Literal)
        .with_grouping(aigrep_core::Grouping::None)
        .with_max_hits(None);
    let search = core.search_at(&query, chrono::Utc::now()).unwrap();
    let hits: Vec<_> = search.groups[0]
        .sessions
        .iter()
        .find(|s| s.session.key.id == S1)
        .unwrap()
        .hits
        .clone();
    assert!(!hits.is_empty());

    for hit in hits {
        let out = h
            .call_ok(
                "read_session",
                json!({ "session": format!("cla:{S1}"), "offset": hit.hit.msg_idx, "limit": 1 }),
            )
            .await;
        let m = &out.structured["messages"][0];
        assert_eq!(m["msgIdx"], hit.hit.msg_idx);
        assert_eq!(m["text"], hit.text);
    }
}

#[tokio::test]
async fn a_message_over_4000_characters_is_cut_and_marked() {
    let fixture = Fixture::of(&["cla"]);
    let file = fixture
        .home
        .path()
        .join(format!(".claude/projects/-tmp-demo/{S1}.jsonl"));
    let long = "é".repeat(4_500);
    let lines = std::fs::read_to_string(&file).unwrap().replace(
        "Why does the API client keep failing with a Rate Limit error?",
        &long,
    );
    std::fs::write(&file, lines).unwrap();
    let h = TestServer::on(fixture).await;

    let out = h
        .call_ok(
            "read_session",
            json!({ "session": format!("cla:{S1}"), "limit": 2 }),
        )
        .await;
    let [long_one, short_one] = [
        &out.structured["messages"][0],
        &out.structured["messages"][1],
    ];
    assert_eq!(long_one["text"], "é".repeat(4_000));
    assert_eq!(long_one["truncated"], true);
    assert_eq!(short_one["truncated"], false);
    assert!(out.text.contains(&format!("{}… (cut)", "é".repeat(4_000))));
}

#[tokio::test]
async fn a_limit_over_the_maximum_is_capped_at_200() {
    let fixture = Fixture::of(&["cla"]);
    let file = fixture
        .home
        .path()
        .join(format!(".claude/projects/-tmp-demo/{S1}.jsonl"));
    let original = std::fs::read_to_string(&file).unwrap();
    let question = original.lines().nth(1).unwrap();
    let mut lines = original.clone();
    for k in 0..250 {
        lines.push_str(&question.replace("\"u-1\"", &format!("\"u-x{k}\"")));
        lines.push('\n');
    }
    std::fs::write(&file, lines).unwrap();
    let h = TestServer::on(fixture).await;

    let out = h
        .call_ok(
            "read_session",
            json!({ "session": format!("cla:{S1}"), "limit": 500 }),
        )
        .await;
    assert_eq!(idxs(&out).len(), 200);
    assert_eq!(out.structured["truncated"], true);
}

#[tokio::test]
async fn a_malformed_or_unknown_reference_is_an_error_with_a_hint() {
    let h = TestServer::on(Fixture::of(&["cla"])).await;

    let text = h.call_err("read_session", json!({ "session": S1 })).await;
    assert!(text.contains("\"<harness code>:<session id>\""), "{text}");

    let text = h
        .call_err("read_session", json!({ "session": format!("xyz:{S1}") }))
        .await;
    assert!(text.contains("Valid codes: "), "{text}");
    assert!(text.contains("cla"), "{text}");

    let text = h
        .call_err(
            "read_session",
            json!({ "session": "cla:99999999-9999-4999-8999-999999999999" }),
        )
        .await;
    assert!(text.contains("No Session `cla:99999999-"), "{text}");
    assert!(text.contains("search_sessions"), "{text}");

    let text = h
        .call_err(
            "read_session",
            json!({ "session": format!("cla:{S1}"), "role": ["robot"] }),
        )
        .await;
    assert!(
        text.contains("`robot` is not a role. Valid roles: user, agent"),
        "{text}"
    );

    // A reference to a Session of another harness, with the same id, is unknown too.
    let text = h
        .call_err("read_session", json!({ "session": format!("cdx:{S1}") }))
        .await;
    assert!(!text.contains("Rate Limit"), "{text}");
}

#[tokio::test]
async fn read_session_never_reveals_redacted_text() {
    let h = TestServer::on(Fixture::of(&["secrets"])).await;
    let out = h
        .call_ok(
            "read_session",
            json!({ "session": "cla:55555555-5555-4555-8555-555555555555" }),
        )
        .await;
    let all = format!("{}\n{}", out.text, out.structured);
    assert!(all.contains("planted token"), "{all}");
    for secret in [
        "ghp_bY6eNZV0oEhTzxePtzPeV0RFSWNAO9kndyTZ",
        "ghp_eJGSSuZoaI0pNbmzNeN6vtVu8JfWJ7pq3wET",
        "Q4yWzSDWQwzSuL8tJNonKSf6e5vX",
    ] {
        assert!(!all.contains(secret), "{secret} leaked:\n{all}");
    }
}

#[tokio::test]
async fn read_session_leaves_the_stores_untouched() {
    let h = TestServer::start().await;
    h.call_ok("read_session", json!({ "session": format!("cla:{S1}") }))
        .await;
    h.call_err("read_session", json!({ "session": "nope" }))
        .await;
    h.assert_stores_unchanged();
}

fn idxs(out: &common::Output) -> Vec<u64> {
    out.structured["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["msgIdx"].as_u64().unwrap())
        .collect()
}

#[tokio::test]
async fn a_page_stops_at_25000_characters_of_text_so_results_stay_small() {
    let fixture = Fixture::of(&["cla"]);
    let file = fixture
        .home
        .path()
        .join(format!(".claude/projects/-tmp-demo/{S1}.jsonl"));
    let original = std::fs::read_to_string(&file).unwrap();
    let question = original.lines().nth(1).unwrap();
    let mut lines = String::new();
    for k in 0..10 {
        let long = format!("{k}{}", "x".repeat(3_999));
        lines.push_str(
            &question.replace("\"u-1\"", &format!("\"u-x{k}\"")).replace(
                "Why does the API client keep failing with a Rate Limit error?",
                &long,
            ),
        );
        lines.push('\n');
    }
    std::fs::write(&file, lines).unwrap();
    let h = TestServer::on(fixture).await;

    let out = h
        .call_ok("read_session", json!({ "session": format!("cla:{S1}") }))
        .await;
    assert_eq!(idxs(&out), [0, 1, 2, 3, 4, 5]);
    assert_eq!(out.structured["truncated"], true);
    assert!(out
        .text
        .ends_with("Messages 0–5 of 10; call again with offset=6"));
}
