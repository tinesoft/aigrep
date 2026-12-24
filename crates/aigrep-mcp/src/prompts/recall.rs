//! `recall`: tells the AI coding tool to search past Sessions on a topic, read the best ones, summarise
//! them with citations and hand back their `resume` commands for the user to run.

use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{GetPromptResult, PromptMessage, Role};
use rmcp::{prompt, prompt_router, ErrorData};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::json;

use crate::Server;

#[derive(Debug, Deserialize, JsonSchema)]
struct RecallArgs {
    /// What to recall: the words to search past Sessions for.
    topic: String,
    /// Only Sessions of this Project: a path, or `"."` for the current Project.
    #[serde(default)]
    project: Option<String>,
}

#[prompt_router(router = "recall_router", vis = "pub(crate)")]
impl Server {
    /// Recall what past AI coding sessions tried and decided on a topic, with citations and
    /// the commands to resume them.
    #[prompt(name = "recall")]
    async fn recall(
        &self,
        Parameters(args): Parameters<RecallArgs>,
    ) -> Result<GetPromptResult, ErrorData> {
        Ok(GetPromptResult::new(vec![PromptMessage::new_text(
            Role::User,
            instructions(&args, self.index.semantic()),
        )])
        .with_description(format!("Recall past sessions on: {}", args.topic)))
    }
}

/// The four steps of the spec, with the `search_sessions` arguments spelled out. With the
/// Semantic model (`semantic`), the first search is by meaning: its Hits include the literal
/// ones, so it replaces the literal search, and fuzzy stays the fallback.
fn instructions(args: &RecallArgs, semantic: bool) -> String {
    let mut search = json!({ "text": args.topic });
    if let Some(project) = &args.project {
        search["project"] = json!(project);
    }
    let mut fuzzy = search.clone();
    fuzzy["mode"] = json!("fuzzy");
    if semantic {
        search["mode"] = json!("semantic");
    }
    format!(
        "Recall what my past AI coding sessions did about: {topic}\n\
         \n\
         1. Call the `search_sessions` tool with {search}. If it finds no Sessions, call it \
         again with {fuzzy}.\n\
         2. Call `read_session` on the top 1–3 Sessions, reading around their Hits: set \
         `offset` a few Messages before a Hit's `msgIdx`.\n\
         3. Summarise what was tried and what was decided. Cite each Session by its reference \
         (`<harness>:<id>`) and its date.\n\
         4. End with each Session's `resume` command for me to run. If `resume` is null, \
         give its `resumeOff` instead: a removed Session, one its Harness no longer keeps, can't \
         be resumed. Never run a `resume` command yourself.",
        topic = args.topic,
    )
}
