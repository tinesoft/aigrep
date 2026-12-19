//! `read_session`: a Session's Messages a page at a time, as indexed (so redacted), optionally
//! filtered by Role.

use aigrep_core::Role;
use rmcp::handler::server::tool::schema_for_output;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock};
use rmcp::{tool, tool_router, ErrorData};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::success;
use crate::index::{rfc3339, Envelope};
use crate::session::{self, CompactSession};
use crate::Server;

const MAX_LIMIT: usize = 200;

/// Characters of a Message's text a result keeps.
const MAX_TEXT: usize = 4_000;

/// Characters of Message text a page holds at most (its first Message aside), so a result
/// stays within the size limits whatever `limit` asks.
const PAGE_TEXT: usize = 25_000;

fn default_limit() -> usize {
    50
}

#[derive(Debug, Deserialize, JsonSchema)]
struct ReadSessionIn {
    /// The session reference, `"<harness code>:<session id>"`, as search_sessions and
    /// sessions_for_file print it.
    session: String,
    /// Index of the first Message to read (a Hit's `msgIdx` minus a few reads around it).
    #[serde(default)]
    #[schemars(default = "zero")]
    offset: usize,
    /// Messages per page. A page also ends before 25,000 characters of text; follow
    /// `truncated` and the text's footer.
    #[serde(default = "default_limit")]
    #[schemars(range(min = 0, max = 200))]
    limit: usize,
    /// Only Messages of these Roles: `user`, `agent`, `tool`, `shell`, `diff`, `code`.
    #[serde(default)]
    role: Vec<String>,
}

fn zero() -> usize {
    0
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct ReadSession {
    #[serde(flatten)]
    envelope: Envelope,
    session: CompactSession,
    /// Messages in the Session, every Role.
    message_count: usize,
    offset: usize,
    /// Whether Messages (of the Roles asked for) follow this page.
    truncated: bool,
    messages: Vec<MessageOut>,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct MessageOut {
    /// The Message's index in the Session, as search_sessions gives it in its Hits.
    msg_idx: u32,
    role: String,
    /// RFC 3339, when recorded.
    ts: Option<String>,
    model: Option<String>,
    /// At most 4,000 characters.
    text: String,
    /// Whether `text` was cut.
    truncated: bool,
}

/// What the Index holds for a reference.
struct Read {
    session: CompactSession,
    message_count: usize,
    messages: Vec<MessageOut>,
    /// `msgIdx` of the first Message (of the Roles asked for) after this page.
    next: Option<u32>,
}

#[tool_router(router = read_session_router, vis = "pub(crate)")]
impl Server {
    /// Reads a Session's Messages a page at a time, from `offset` (a Message index: pass a
    /// Hit's `msgIdx` minus a few to read around it), optionally only some Roles. Each
    /// Message's text is capped at 4,000 characters, and secrets are redacted.
    #[tool(
        output_schema = schema_for_output::<ReadSession>(),
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn read_session(
        &self,
        Parameters(input): Parameters<ReadSessionIn>,
    ) -> Result<CallToolResult, ErrorData> {
        let key = match session::parse_reference(&input.session) {
            Ok(key) => key,
            Err(hint) => return Ok(error(hint)),
        };
        let roles = match roles(&input.role) {
            Ok(roles) => roles,
            Err(hint) => return Ok(error(hint)),
        };
        let (offset, limit) = (input.offset, input.limit.min(MAX_LIMIT));
        let (envelope, read) = self
            .index
            .read(move |core, _| {
                let Some(summary) = core.session(&key)? else {
                    return Ok(None);
                };
                let session = CompactSession::of(core, &summary)?;
                let transcript = core.transcript(&key)?;
                let message_count = transcript.messages.len();
                let wanted = transcript.messages.iter().filter(|m| {
                    m.idx as usize >= offset && (roles.is_empty() || roles.contains(&m.role))
                });
                let mut messages: Vec<MessageOut> = Vec::new();
                let mut chars = 0;
                let mut wanted = wanted.peekable();
                while let Some(m) = wanted.peek() {
                    let (text, cut) = cap(&m.text);
                    let len = text.chars().count();
                    if messages.len() == limit || (!messages.is_empty() && chars + len > PAGE_TEXT)
                    {
                        break;
                    }
                    chars += len;
                    messages.push(MessageOut {
                        msg_idx: m.idx,
                        role: m.role.name().to_string(),
                        ts: m.ts.map(rfc3339),
                        model: m.model.clone(),
                        text,
                        truncated: cut || transcript.is_truncated(m.idx),
                    });
                    wanted.next();
                }
                let next = wanted.next().map(|m| m.idx);
                Ok(Some(Read {
                    session,
                    message_count,
                    messages,
                    next,
                }))
            })
            .await?;
        let Some(read) = read else {
            return Ok(error(format!(
                "No Session `{}` in the Index. Pass a session reference as search_sessions or \
                 sessions_for_file print it.",
                input.session
            )));
        };

        let env = self.index.env();
        let mut blocks = vec![read.session.header(env)];
        blocks.extend(read.messages.iter().map(block));
        match (read.messages.first(), read.messages.last()) {
            (Some(first), Some(last)) => {
                if let Some(next) = read.next {
                    blocks.push(format!(
                        "Messages {}–{} of {}; call again with offset={next}",
                        first.msg_idx, last.msg_idx, read.message_count
                    ));
                }
            }
            _ => blocks.push(format!(
                "No Messages from offset={offset} ({} in all).",
                read.message_count
            )),
        }
        let out = ReadSession {
            envelope,
            session: read.session,
            message_count: read.message_count,
            offset,
            truncated: read.next.is_some(),
            messages: read.messages,
        };
        success(blocks.join("\n\n"), &out)
    }
}

/// An `isError` result whose text is `hint`.
fn error(hint: String) -> CallToolResult {
    CallToolResult::error(vec![ContentBlock::text(hint)])
}

/// The Roles named in `names`; empty means every Role.
fn roles(names: &[String]) -> Result<Vec<Role>, String> {
    names
        .iter()
        .map(|name| {
            Role::from_name(name).ok_or_else(|| {
                let valid: Vec<&str> = Role::ALL.iter().map(|r| r.name()).collect();
                format!("`{name}` is not a Role. Valid Roles: {}", valid.join(", "))
            })
        })
        .collect()
}

/// `text` capped at [`MAX_TEXT`] characters, and whether it was cut.
fn cap(text: &str) -> (String, bool) {
    match text.char_indices().nth(MAX_TEXT) {
        Some((at, _)) => (text[..at].to_string(), true),
        None => (text.to_string(), false),
    }
}

/// `#<msgIdx> <glyph> <role> · <time> · <model>`, then the text.
fn block(m: &MessageOut) -> String {
    let role = Role::from_name(&m.role).map_or("", |r| r.glyph());
    let mut head = vec![format!("#{} {role} {}", m.msg_idx, m.role)];
    head.extend(m.ts.as_deref().map(session::minutes));
    head.extend(m.model.clone());
    let cut = if m.truncated { "… (cut)" } else { "" };
    format!("{}\n{}{cut}", head.join(" · "), m.text)
}
