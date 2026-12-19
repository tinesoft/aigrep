//! `list_sources`: the state of each Harness's Store, as `aigrep sources` shows it.

mod common;

use common::{Fixture, TestServer, PLANTED_SECRETS, VAULT};
use serde_json::json;

#[tokio::test]
async fn list_sources_is_a_read_only_tool_with_an_input_and_output_schema() {
    let h = TestServer::start().await;
    let tool = h.tool("list_sources").await;

    let a = tool.annotations.expect("annotations");
    assert_eq!(a.read_only_hint, Some(true));
    assert_eq!(a.destructive_hint, Some(false));
    assert_eq!(a.idempotent_hint, Some(true));
    assert_eq!(a.open_world_hint, Some(false));
    assert_eq!(tool.input_schema.get("type"), Some(&json!("object")));
    let output = tool.output_schema.expect("outputSchema");
    assert_eq!(output.get("type"), Some(&json!("object")));
}

#[tokio::test]
async fn list_sources_gives_each_harness_as_aigrep_sources_does() {
    let h = TestServer::on(Fixture::of(&["cla"])).await;
    let out = h.call_ok("list_sources", json!({})).await;

    let s = &out.structured;
    assert!(s["indexedAt"].is_string(), "{s:#}");
    assert_eq!(s["indexing"], false);
    let sources = s["sources"].as_array().unwrap();
    assert_eq!(sources.len(), aigrep_core::adapters::registry().len());
    let cla = &sources[0];
    assert_eq!(cla["harness"], "cla");
    assert_eq!(cla["harnessName"], "Claude Code");
    assert_eq!(cla["family"], "anthropic");
    assert_eq!(cla["support"], "full");
    assert_eq!(cla["found"], true);
    assert_eq!(cla["stores"], json!(["~/.claude/projects"]));
    assert_eq!(cla["sessions"], 3);
    assert!(cla["size"].as_u64().unwrap() > 0);
    assert!(cla["lastIndexed"].is_string());
    assert_eq!(cla["warnings"][0]["kind"], "parse_errors");
    assert!(cla["warnings"][0]["text"]
        .as_str()
        .unwrap()
        .starts_with("1 unreadable record · first: line 21:"));
    let cdx = sources.iter().find(|x| x["harness"] == "cdx").unwrap();
    assert_eq!(cdx["found"], false);
    assert_eq!(cdx["lastIndexed"], serde_json::Value::Null);

    insta::assert_snapshot!(out.text);
}

#[tokio::test]
async fn list_sources_on_every_fixture_validates_and_leaves_the_stores_untouched() {
    let h = TestServer::start().await;
    let out = h.call_ok("list_sources", json!({})).await;

    let found = out.structured["sources"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["found"] == true)
        .count();
    assert!(found > 1, "{}", out.text);
    h.assert_stores_unchanged();
}

#[tokio::test]
async fn planted_secrets_never_reach_a_result() {
    let fixture = Fixture::of(&["secrets"]);
    // A record that won't parse, holding a secret: its warning must not quote it.
    fixture.append(
        VAULT,
        &format!("{{\"type\": \"user\", {} }}", PLANTED_SECRETS[1]),
    );
    let h = TestServer::on(fixture).await;

    let out = h.call_ok("list_sources", json!({})).await;
    let cla = &out.structured["sources"][0];
    assert_eq!(cla["sessions"], 1, "{}", out.text);
    assert_eq!(cla["warnings"][0]["kind"], "parse_errors", "{}", out.text);
    let all = format!("{}\n{}", out.text, out.structured);
    for secret in PLANTED_SECRETS {
        assert!(!all.contains(secret), "{secret} leaked:\n{all}");
    }
}
