//! `sessions_for_file`: the Sessions that touched a file, newest first, as `aigrep --file`
//! lists them.

use rmcp::handler::server::tool::schema_for_output;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::CallToolResult;
use rmcp::service::RequestContext;
use rmcp::{tool, tool_router, RoleServer};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{success, Output};
use crate::calling::Calling;
use crate::failure::Failure;
use crate::index::Envelope;
use crate::paging::Page;
use crate::session::CompactSession;
use crate::{paths, Server};

const MAX_LIMIT: usize = 100;

fn default_limit() -> usize {
    20
}

#[derive(Debug, Deserialize, JsonSchema)]
struct SessionsForFileIn {
    /// The file: absolute, `~/…`, or relative to the directory the server runs in (the repo).
    /// A recorded path matches when it ends with this one.
    path: String,
    /// Sessions per page.
    #[serde(default = "default_limit")]
    #[schemars(range(min = 0, max = 100))]
    limit: usize,
    /// Sessions to skip, for the next page.
    #[serde(default)]
    offset: usize,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct SessionsForFile {
    #[serde(flatten)]
    envelope: Envelope,
    /// The path as resolved and matched.
    path: String,
    /// Sessions that touched it, over every page.
    total: usize,
    offset: usize,
    /// Whether more Sessions follow this page.
    truncated: bool,
    /// Newest first.
    sessions: Vec<CompactSession>,
}

impl Output for SessionsForFile {
    fn envelope(&self) -> &Envelope {
        &self.envelope
    }
}

#[tool_router(router = sessions_for_file_router, vis = "pub(crate)")]
impl Server {
    /// Lists the Sessions that read, edited or mentioned a file, newest first (as
    /// `aigrep --file`), each with its session reference for `read_session` and its resume
    /// command (a removed Session, one its Harness no longer keeps, has none).
    #[tool(output_schema = schema_for_output::<SessionsForFile>())]
    async fn sessions_for_file(
        &self,
        Parameters(input): Parameters<SessionsForFileIn>,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, Failure> {
        let env = self.index.env().clone();
        let calling = Calling::of(&env, &ctx.meta.0 .0, ctx.client_info().as_ref());
        let path = paths::resolve(&env, &input.path);
        let wanted = path.clone();
        let (envelope, page) = self
            .index
            .read(move |core, _| {
                let mut all = core.sessions_touching(&wanted)?;
                all.retain(|s| !calling.is(&s.key));
                Page::of(all, input.offset, input.limit, MAX_LIMIT)
                    .try_map(|s| CompactSession::of(core, &s))
            })
            .await?;

        let shown = paths::display(&env, &path);
        let mut lines = vec![match page.total {
            0 => format!("No Session touched {shown}."),
            1 => format!("1 Session touched {shown}:"),
            n => format!("{n} Sessions touched {shown}, newest first:"),
        }];
        lines.extend(page.items.iter().map(|s| s.line(&env)));
        lines.extend(page.footer());
        let out = SessionsForFile {
            envelope,
            path: path.display().to_string(),
            total: page.total,
            offset: page.offset,
            truncated: page.truncated,
            sessions: page.items,
        };
        success(lines.join("\n"), &out)
    }
}
