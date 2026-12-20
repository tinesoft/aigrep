//! `mode: semantic`: offered when the Semantic model is installed, refused with the enable hint
//! when it isn't. The server never downloads; it embeds missing Messages before it answers.

mod common;

use common::{Fixture, TestServer};
use serde_json::json;

#[tokio::test]
async fn without_the_model_a_semantic_search_asks_the_user_to_enable_it_and_downloads_nothing() {
    let h = TestServer::on(Fixture::of(&["cla"])).await;

    let text = h
        .call_err(
            "search_sessions",
            json!({ "text": "rate limit", "mode": "semantic" }),
        )
        .await;

    assert!(
        text.contains("ask the user to run `aigrep index --semantic`"),
        "{text}"
    );
    assert!(!h.fixture.semantic_dir().exists(), "nothing downloaded");
    h.assert_stores_unchanged();
}

const WHY: &str = "Why does the API client keep failing with a Rate Limit error?";

/// The cla fixture with the tiny Semantic model installed and nothing embedded yet.
fn semantic_fixture() -> Fixture {
    let fx = Fixture::of(&["cla"]);
    fx.install_semantic_model();
    fx
}

#[tokio::test]
async fn a_semantic_search_embeds_missing_messages_first_and_gives_each_hit_its_similarity() {
    let h = TestServer::on(semantic_fixture()).await;

    let out = h
        .call_ok(
            "search_sessions",
            json!({ "text": WHY, "mode": "semantic", "hitsPerSession": 10 }),
        )
        .await;

    let hits: Vec<&serde_json::Value> = out.structured["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|s| s["hits"].as_array().unwrap())
        .collect();
    // Nothing had a vector when the server started: every Hit by meaning was embedded first.
    let best = hits
        .iter()
        .max_by(|a, b| {
            let sim = |h: &&&serde_json::Value| h["similarity"].as_f64().unwrap_or(-1.0);
            sim(a).total_cmp(&sim(b))
        })
        .expect("hits");
    assert_eq!(best["text"], WHY, "{:#}", out.structured);
    assert!(best["similarity"].as_f64().unwrap() > 0.98);
    assert!(best["similarity"].as_f64().unwrap() <= 1.0);
    // A Hit by meaning alone holds none of the words: its ranges are empty.
    assert!(
        hits.iter()
            .any(|h| h["ranges"] == json!([]) && h["similarity"].is_number()),
        "{:#}",
        out.structured
    );
    h.assert_stores_unchanged();
}

#[tokio::test]
async fn other_modes_give_no_similarity() {
    let h = TestServer::on(semantic_fixture()).await;

    let out = h
        .call_ok("search_sessions", json!({ "text": "rate limit" }))
        .await;

    let first = &out.structured["sessions"][0]["hits"][0];
    assert!(first.get("similarity").is_none(), "{first:#}");
}

async fn description(h: &TestServer) -> String {
    h.tool("search_sessions")
        .await
        .description
        .expect("a description")
        .to_string()
}

#[tokio::test]
async fn the_tool_description_offers_semantic_search_only_when_the_model_is_installed() {
    let off = TestServer::on(Fixture::of(&["cla"])).await;
    let text = description(&off).await;
    assert!(!text.to_lowercase().contains("semantic"), "{text}");
    assert!(!text.contains("meaning"), "{text}");

    let on = TestServer::on(semantic_fixture()).await;
    let text = description(&on).await;
    assert!(text.contains("semantic"), "{text}");
    assert!(text.contains("meaning"), "{text}");
}

#[tokio::test]
async fn a_model_installed_while_the_server_runs_is_offered_after_the_next_refresh() {
    let h = TestServer::on(Fixture::of(&["cla"])).await;
    assert!(!description(&h).await.contains("semantic"));

    h.fixture.install_semantic_model();
    h.call_ok("list_sources", json!({})).await;

    assert!(description(&h).await.contains("semantic"));
}
