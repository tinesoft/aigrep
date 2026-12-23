//! Why a tool call got no answer from the Index.

use aigrep_core::{AtStake, Error};
use rmcp::handler::server::tool::IntoCallToolResult;
use rmcp::model::{CallToolResponse, CallToolResult, ContentBlock};
use rmcp::ErrorData;

/// What a tool gives instead of a result.
#[derive(Debug)]
pub(crate) enum Failure {
    /// The Index needs a rebuild that would drop removed Sessions (ADR 0007). An `isError`
    /// result, so that the text reaches the model: some MCP hosts keep protocol errors from it.
    WouldDropRemoved(AtStake),
    /// Anything else: a protocol error.
    Internal(ErrorData),
}

impl From<ErrorData> for Failure {
    fn from(e: ErrorData) -> Self {
        Failure::Internal(e)
    }
}

impl From<Error> for Failure {
    fn from(e: Error) -> Self {
        match e {
            Error::WouldDropRemoved(at_stake) => Failure::WouldDropRemoved(at_stake),
            e => Failure::Internal(ErrorData::internal_error(format!("aigrep: {e}"), None)),
        }
    }
}

impl IntoCallToolResult for Failure {
    fn into_call_tool_result(self) -> Result<CallToolResponse, ErrorData> {
        match self {
            Failure::WouldDropRemoved(at_stake) => {
                let text = ask_the_user(&at_stake);
                Ok(CallToolResult::error(vec![ContentBlock::text(text)]).into())
            }
            Failure::Internal(e) => Err(e),
        }
    }
}

/// Says what is at stake and sends the decision to the user. It names no command that rebuilds
/// the Index: the model could run it.
fn ask_the_user(at_stake: &AtStake) -> String {
    let (why, choice) = match at_stake {
        AtStake::Sessions(dropped) => {
            let n = dropped.count();
            let s = if n == 1 { "" } else { "s" };
            let removed = if dropped.unreadable == 0 {
                "removed "
            } else {
                ""
            };
            (
                format!(
                    "aigrep's Index must be rebuilt, which would drop {n} {removed}Session{s} for \
                     good ({})",
                    // The core's words, with the glossary's capitals this text uses.
                    dropped
                        .why()
                        .replace("harness", "Harness")
                        .replace("store", "Store")
                ),
                "it asks first, and can export them",
            )
        }
        AtStake::Unreadable(why) => (
            format!(
                "aigrep's Index can't be read ({why}), and rebuilding it would drop any removed \
                 Session it holds for good"
            ),
            "it asks before rebuilding the Index",
        ),
    };
    format!(
        "{why}. This server never does that, and left the Index as it is. Explain this to the \
         user, and ask the user to run `aigrep` in a terminal ({choice}). Don't rebuild or \
         delete the Index yourself: that is the user's decision. Once they have done it, call \
         this tool again; the server needs no restart."
    )
}
