//! One module per tool. Each declares its own `#[tool_router(router = <tool>_router)]` impl
//! block on [`Server`]; [`router`] sums them.

mod list_sources;

use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::model::{CallToolResult, ContentBlock};
use rmcp::ErrorData;
use serde::Serialize;

use crate::Server;

/// Every tool the server serves.
pub(crate) fn router() -> ToolRouter<Server> {
    Server::list_sources_router()
}

/// A successful result: readable `text` plus `out` as `structuredContent`.
pub(crate) fn success(text: String, out: &impl Serialize) -> Result<CallToolResult, ErrorData> {
    let structured =
        serde_json::to_value(out).map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
    let mut result = CallToolResult::success(vec![ContentBlock::text(text)]);
    result.structured_content = Some(structured);
    Ok(result)
}
