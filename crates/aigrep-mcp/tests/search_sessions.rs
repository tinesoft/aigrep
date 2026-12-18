//! `search_sessions`: the TUI's `Query` (free text plus Facets) as a tool, giving ranked
//! Sessions with their best Hits and a resume command each.

mod common;

use common::{Fixture, Harness};
use serde_json::{json, Value};

const S1: &str = "11111111-1111-4111-8111-111111111111";
const S2: &str = "22222222-2222-4222-8222-222222222222";

fn ids(out: &common::Output) -> Vec<String> {
    out.structured["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["session"].as_str().unwrap().to_string())
        .collect()
}

#[tokio::test]
async fn search_sessions_is_a_read_only_tool_with_an_input_and_output_schema() {
    let h = Harness::on(Fixture::of(&["cla"])).await;
    let tool = h.tool("search_sessions").await;

    let a = tool.annotations.expect("annotations");
    assert_eq!(a.read_only_hint, Some(true));
    assert_eq!(a.destructive_hint, Some(false));
    assert_eq!(a.idempotent_hint, Some(true));
    assert_eq!(a.open_world_hint, Some(false));
    let input = &tool.input_schema;
    assert_eq!(input.get("required"), None, "every input is optional");
    let props = &input["properties"];
    for key in [
        "text",
        "mode",
        "harness",
        "role",
        "after",
        "before",
        "project",
        "branch",
        "model",
        "sort",
        "limit",
        "offset",
        "hitsPerSession",
    ] {
        assert!(props.get(key).is_some(), "no `{key}` in {props:#}");
    }
    assert_eq!(props["limit"]["default"], 10);
    assert_eq!(props["limit"]["maximum"], 50);
    assert_eq!(props["hitsPerSession"]["default"], 3);
    assert_eq!(props["hitsPerSession"]["maximum"], 10);
    assert!(tool.output_schema.is_some());
}

#[tokio::test]
async fn a_search_gives_ranked_sessions_with_their_best_hits_and_resume_commands() {
    let h = Harness::on(Fixture::of(&["cla"])).await;
    let out = h
        .call_ok("search_sessions", json!({ "text": "rate limit" }))
        .await;

    let s = &out.structured;
    assert!(s["indexedAt"].is_string(), "{s:#}");
    assert_eq!(s["indexing"], false);
    assert_eq!(s["total"], 3, "{s:#}");
    assert_eq!(s["offset"], 0);
    assert_eq!(s["truncated"], false);
    assert_eq!(
        ids(&out),
        [
            format!("cla:{S1}"),
            "cla:agent-a1b2c3".to_string(),
            format!("cla:{S2}")
        ]
    );

    let best = &s["sessions"][0];
    assert_eq!(best["project"], "/tmp/demo");
    assert_eq!(best["resume"], format!("claude --resume {S1}"));
    assert_eq!(best["relevance"], 1.0);
    assert_eq!(best["hitCount"], 3, "{best:#}");
    let hits = best["hits"].as_array().unwrap();
    assert_eq!(hits.len(), 3, "hitsPerSession defaults to 3");
    let first = &hits[0];
    assert_eq!(first["msgIdx"], 0);
    assert_eq!(first["role"], "user");
    assert_eq!(first["ts"], "2026-11-02T14:03:00Z");
    assert_eq!(first["model"], Value::Null);
    assert_eq!(
        first["text"],
        "Why does the API client keep failing with a Rate Limit error?"
    );
    assert_eq!(first["ranges"], json!([[44, 48], [49, 54]]));
    let relevance = s["sessions"][2]["relevance"].as_f64().unwrap();
    assert!(0.0 < relevance && relevance < 1.0, "{relevance}");
    assert_eq!(
        relevance,
        (relevance * 1000.0).round() / 1000.0,
        "3 decimals"
    );
    let subagent = &s["sessions"][1];
    assert_eq!(subagent["resume"], format!("claude --resume {S1}"));

    insta::assert_snapshot!(out.text);
}
