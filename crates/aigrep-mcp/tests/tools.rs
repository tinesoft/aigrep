//! `tools/list`: the server serves four read-only tools, each with an input and output schema.

mod common;

use common::{Fixture, TestServer};
use serde_json::json;

#[tokio::test]
async fn the_server_lists_four_read_only_tools_each_with_an_input_and_output_schema() {
    let h = TestServer::on(Fixture::of(&["cla"])).await;
    let tools = h.tools().await;

    let mut names: Vec<&str> = tools.iter().map(|t| t.name.as_ref()).collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "list_sources",
            "read_session",
            "search_sessions",
            "sessions_for_file"
        ]
    );
    for tool in &tools {
        let name = &tool.name;
        assert_eq!(
            tool.input_schema.get("type"),
            Some(&json!("object")),
            "{name}"
        );
        let output = tool.output_schema.as_ref().expect("an outputSchema");
        assert_eq!(output.get("type"), Some(&json!("object")), "{name}");
        let a = tool.annotations.as_ref().expect("annotations");
        assert_eq!(a.read_only_hint, Some(true), "{name}");
        assert_eq!(a.destructive_hint, Some(false), "{name}");
        assert_eq!(a.idempotent_hint, Some(true), "{name}");
        assert_eq!(a.open_world_hint, Some(false), "{name}");
    }
}
