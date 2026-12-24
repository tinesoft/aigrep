//! One module per tool. Each declares its own `#[tool_router(router = <tool>_router)]` impl
//! block on [`Server`]; [`router`] sums them and marks every tool read-only.

mod list_sources;
mod read_session;
mod search_sessions;
mod sessions_for_file;

use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::model::{CallToolResult, ContentBlock, Tool, ToolAnnotations};
use rmcp::ErrorData;
use serde::Serialize;

use crate::failure::Failure;
use crate::index::{Envelope, INDEXING_WARNING};
use crate::Server;

/// Every tool the server serves, each with [`read_only`] annotations.
pub(crate) fn router() -> ToolRouter<Server> {
    let mut router = Server::list_sources_router()
        + Server::sessions_for_file_router()
        + Server::read_session_router()
        + Server::search_sessions_router();
    for route in router.map.values_mut() {
        route.attr.annotations = Some(read_only());
    }
    router
}

/// Every tool as `tools/list` gives it: `search_sessions` offers semantic mode only while the
/// Semantic model is installed (`semantic`).
pub(crate) fn list(router: &ToolRouter<Server>, semantic: bool) -> Vec<Tool> {
    let mut tools = router.list_all();
    for tool in &mut tools {
        if tool.name == "search_sessions" {
            tool.description = Some(search_sessions::description(semantic).into());
        }
    }
    tools
}

/// What every tool is: read-only, not destructive, idempotent, and closed-world (it reads only
/// the local Index).
fn read_only() -> ToolAnnotations {
    ToolAnnotations::from_raw(None, Some(true), Some(false), Some(true), Some(false))
}

/// A tool's `structuredContent`: it carries the [`Envelope`].
pub(crate) trait Output: Serialize {
    fn envelope(&self) -> &Envelope;
}

/// A successful result: readable `text` plus `out` as `structuredContent`. The text starts
/// with [`INDEXING_WARNING`] when `out`'s envelope says a rescan is still running.
pub(crate) fn success(text: String, out: &impl Output) -> Result<CallToolResult, Failure> {
    let structured =
        serde_json::to_value(out).map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
    let text = if out.envelope().indexing {
        format!("{INDEXING_WARNING}\n\n{text}")
    } else {
        text
    };
    let mut result = CallToolResult::success(vec![ContentBlock::text(text)]);
    result.structured_content = Some(structured);
    Ok(result)
}

/// An `isError` result whose text is `hint`: how to fix the call. It never quotes a transcript.
pub(crate) fn refuse(hint: String) -> Result<CallToolResult, Failure> {
    Ok(CallToolResult::error(vec![ContentBlock::text(hint)]))
}
