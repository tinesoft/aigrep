//! The aigrep MCP server: a read-only front end to the Index for MCP hosts.
//!
//! [`Server`] holds the Index; each tool lives in its own module under `tools/` and adds its
//! router in `tools::router`, and each prompt likewise under `prompts/`. What the list tools
//! share: `session` (the session reference and the compact session), `paths` (resolving a path
//! the MCP host passes), `paging` and `calling` (the calling session, which they leave out).

mod args;
mod calling;
mod clock;
mod index;
mod paging;
mod paths;
mod prompts;
mod session;
mod tools;

use std::sync::Arc;

pub use clock::{Clock, SystemClock};

use aigrep_core::adapters::{self, Adapter};
use aigrep_core::Env;
use rmcp::handler::server::router::prompt::PromptRouter;
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::{prompt_handler, tool_handler, ServerHandler};
use tokio::task::JoinHandle;

use index::Index;

/// The MCP server. Cheap to clone: clones share the Index.
#[derive(Clone)]
pub struct Server {
    index: Arc<Index>,
    tool_router: ToolRouter<Server>,
    prompt_router: PromptRouter<Server>,
}

impl Server {
    /// A server on the Index `env` locates, with `config.toml` read as the headless CLI reads
    /// it. Nothing is opened until the first rescan or tool call.
    pub fn new(env: Env, clock: impl Clock) -> Self {
        Self::with_adapters(env, clock, adapters::registry())
    }

    /// [`Server::new`], indexing only `adapters` (for tests).
    pub fn with_adapters(
        env: Env,
        clock: impl Clock,
        adapters: &'static [&'static dyn Adapter],
    ) -> Self {
        Server {
            index: Arc::new(Index::new(env.configured(), adapters, Arc::new(clock))),
            tool_router: tools::router(),
            prompt_router: prompts::router(),
        }
    }

    /// Starts one incremental rescan without waiting for it; call it once the transport is
    /// connected. A failure goes to stderr and fails no call.
    pub fn start_background_rescan(&self) -> JoinHandle<()> {
        self.index.start_rescan()
    }
}

#[tool_handler(
    router = self.tool_router,
    name = "aigrep-mcp",
    instructions = "Search and read past AI coding sessions from every harness on this machine. \
                    Read-only: it never resumes a session or writes to a store."
)]
#[prompt_handler(router = self.prompt_router)]
impl ServerHandler for Server {}
