//! `list_sources`: the state of each Harness's Store, the data of `aigrep sources --json` and
//! the table of `aigrep sources`.

use aigrep_core::{Source, Support};
use rmcp::handler::server::tool::schema_for_output;
use rmcp::model::CallToolResult;
use rmcp::{tool, tool_router, ErrorData};
use schemars::JsonSchema;
use serde::Serialize;

use super::success;
use crate::index::{rfc3339, Envelope};
use crate::Server;

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct ListSources {
    #[serde(flatten)]
    envelope: Envelope,
    /// Every Harness aigrep knows, in table order.
    sources: Vec<SourceOut>,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct SourceOut {
    /// Harness code, as `search_sessions` takes it (`cla`, `cdx`, …).
    harness: String,
    harness_name: String,
    /// Model family (`anthropic`, `openai`, …).
    family: String,
    support: SupportLevel,
    /// Whether any Store of this Harness exists on this machine.
    found: bool,
    /// Where its Stores live, highest priority first.
    stores: Vec<String>,
    /// Sessions in the Index.
    sessions: usize,
    /// Bytes of Store files found.
    size: u64,
    /// When its Stores were last checked (RFC 3339), or null when none was found.
    last_indexed: Option<String>,
    /// Problems the last read of its Stores met.
    warnings: Vec<WarningOut>,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
enum SupportLevel {
    Full,
    Partial,
    Experimental,
}

#[derive(Debug, Serialize, JsonSchema)]
struct WarningOut {
    /// `unknown_schema`, `encrypted`, `parse_errors` or `store_unreadable`.
    kind: String,
    text: String,
}

impl From<&Source> for SourceOut {
    fn from(s: &Source) -> Self {
        // The CLI's JSON record is the one source of the warning kinds and the family name.
        let json = s.to_json();
        let str_of = |v: &serde_json::Value| v.as_str().unwrap_or_default().to_string();
        SourceOut {
            harness: s.info.id.code().to_string(),
            harness_name: s.info.name.to_string(),
            family: str_of(&json["family"]),
            support: match s.info.support {
                Support::Full => SupportLevel::Full,
                Support::Partial => SupportLevel::Partial,
                Support::Experimental => SupportLevel::Experimental,
            },
            found: s.found(),
            stores: s.store_labels().into_iter().map(String::from).collect(),
            sessions: s.sessions,
            size: s.bytes,
            last_indexed: s.indexed.map(rfc3339),
            warnings: json["warnings"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|w| WarningOut {
                    kind: str_of(&w["kind"]),
                    text: str_of(&w["text"]),
                })
                .collect(),
        }
    }
}

#[tool_router(router = list_sources_router, vis = "pub(crate)")]
impl Server {
    /// Lists every Harness aigrep reads: its support level, where its Stores live, how many
    /// Sessions and bytes the Index holds for it, when it was last indexed and any warnings.
    #[tool(
        output_schema = schema_for_output::<ListSources>(),
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn list_sources(&self) -> Result<CallToolResult, ErrorData> {
        let (envelope, (sources, now)) = self
            .index
            .read(|core, now| Ok((core.sources()?, now)))
            .await?;
        let text = aigrep_core::sources_table(&sources, now);
        let out = ListSources {
            envelope,
            sources: sources.iter().map(SourceOut::from).collect(),
        };
        success(text, &out)
    }
}
