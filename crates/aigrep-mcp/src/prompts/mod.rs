//! One module per prompt. Each declares its own `#[prompt_router(router = <prompt>_router)]`
//! impl block on [`Server`]; [`router`] sums them.

mod recall;

use rmcp::handler::server::router::prompt::PromptRouter;

use crate::Server;

/// Every prompt the server serves.
pub(crate) fn router() -> PromptRouter<Server> {
    Server::recall_router()
}
