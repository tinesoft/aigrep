//! One module per tool. Each declares its own `#[tool_router(router = <tool>_router)]` impl
//! block on [`Server`]; [`router`] sums them.

mod list_sources;
mod read_session;
mod search_sessions;
mod sessions_for_file;

use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::model::{CallToolResult, ContentBlock};
use rmcp::ErrorData;
use serde::Serialize;

use crate::index::INDEXING_WARNING;
use crate::Server;

/// Every tool the server serves.
pub(crate) fn router() -> ToolRouter<Server> {
    Server::list_sources_router()
        + Server::sessions_for_file_router()
        + Server::read_session_router()
        + Server::search_sessions_router()
}

/// A successful result: readable `text` plus `out` as `structuredContent`. The text starts
/// with [`INDEXING_WARNING`] when `out`'s envelope says a rescan is still running.
pub(crate) fn success(text: String, out: &impl Serialize) -> Result<CallToolResult, ErrorData> {
    let structured =
        serde_json::to_value(out).map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
    let text = if structured["indexing"] == true {
        format!("{INDEXING_WARNING}\n\n{text}")
    } else {
        text
    };
    let mut result = CallToolResult::success(vec![ContentBlock::text(text)]);
    result.structured_content = Some(structured);
    Ok(result)
}
