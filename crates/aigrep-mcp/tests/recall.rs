//! The `recall` prompt: tells the agent to search past Sessions on a topic, read the best ones,
//! summarise them with citations and hand back their `resume` commands.

mod common;

use common::{Fixture, TestServer};
use rmcp::model::{GetPromptRequestParams, GetPromptResult};
use serde_json::{json, Value};

async fn get_recall(h: &TestServer, args: Value) -> GetPromptResult {
    h.client
        .get_prompt(
            GetPromptRequestParams::new("recall").with_arguments(args.as_object().unwrap().clone()),
        )
        .await
        .expect("prompts/get recall")
}

/// The prompt as its description, then each message as `[role]` and its text.
fn render(r: &GetPromptResult) -> String {
    let mut out = format!("description: {}\n", r.description.as_deref().unwrap_or("-"));
    for m in &r.messages {
        let role = serde_json::to_value(&m.role).unwrap();
        let text = &m.content.as_text().expect("text content").text;
        out.push_str(&format!("\n[{}]\n{text}\n", role.as_str().unwrap()));
    }
    out
}

#[tokio::test]
async fn prompts_list_shows_recall_with_a_required_topic_and_an_optional_project() {
    let h = TestServer::start().await;
    let prompts = h.client.list_all_prompts().await.unwrap();

    let recall = prompts
        .iter()
        .find(|p| p.name == "recall")
        .expect("recall prompt");
    assert!(recall.description.is_some());
    let args: Vec<(String, Option<bool>)> = recall
        .arguments
        .iter()
        .flatten()
        .map(|a| (a.name.clone(), a.required))
        .collect();
    assert!(
        args.contains(&("topic".to_string(), Some(true))),
        "{args:?}"
    );
    assert!(
        args.contains(&("project".to_string(), Some(false))),
        "{args:?}"
    );
    let project = recall
        .arguments
        .iter()
        .flatten()
        .find(|a| a.name == "project")
        .unwrap();
    assert!(
        project
            .description
            .as_deref()
            .unwrap_or("")
            .contains("\".\""),
        "{project:?}"
    );
}

#[tokio::test]
async fn recall_tells_the_agent_to_search_read_summarise_and_hand_back_resume_commands() {
    let h = TestServer::start().await;
    let r = get_recall(&h, json!({ "topic": "retry backoff" })).await;

    let text = render(&r);
    assert!(!text.contains("project"), "{text}");
    insta::assert_snapshot!(text);
}

#[tokio::test]
async fn with_the_semantic_model_recall_searches_by_meaning_before_trying_fuzzy() {
    let fx = Fixture::of(&["cla"]);
    fx.install_semantic_model();
    let h = TestServer::on(fx).await;
    let r = get_recall(&h, json!({ "topic": "retry backoff" })).await;

    let text = render(&r);
    let semantic = text
        .find(r#"{"mode":"semantic","text":"retry backoff"}"#)
        .expect(&text);
    let fuzzy = text
        .find(r#"{"mode":"fuzzy","text":"retry backoff"}"#)
        .expect(&text);
    assert!(semantic < fuzzy, "{text}");
    insta::assert_snapshot!(text);
}

#[tokio::test]
async fn without_the_semantic_model_recall_never_mentions_it() {
    let h = TestServer::start().await;
    let r = get_recall(&h, json!({ "topic": "retry backoff" })).await;

    assert!(!render(&r).contains("semantic"));
}

#[tokio::test]
async fn recall_passes_the_project_to_the_search_only_when_given() {
    let h = TestServer::start().await;
    let r = get_recall(&h, json!({ "topic": "retry backoff", "project": "." })).await;

    let text = render(&r);
    assert!(text.contains(r#""project":".""#), "{text}");
    insta::assert_snapshot!(text);
}

#[tokio::test]
async fn recall_without_a_topic_is_an_invalid_params_error() {
    let h = TestServer::start().await;
    let err = h
        .client
        .get_prompt(GetPromptRequestParams::new("recall"))
        .await
        .expect_err("missing topic");
    assert!(err.to_string().contains("topic"), "{err}");
}
