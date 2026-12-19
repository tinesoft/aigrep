//! The calling session: the one the MCP host says is calling the server, which the list tools
//! leave out so the AI coding tool never "recalls" the conversation it is in (spec §3).
//!
//! The id comes from the call's `_meta` first (exact, never stale), else from the environment
//! the server was spawned with. Best effort: a missing, empty, malformed or unknown id simply
//! excludes nothing.

use aigrep_core::{Env, HarnessId, SessionKey};
use rmcp::model::{Implementation, JsonObject};

/// `tools/call` `_meta` keys that carry the calling session's id.
const META_KEYS: [(&str, HarnessId); 3] = [
    ("threadId", HarnessId::Cdx),
    ("ai.opencode/sessionID", HarnessId::Opc),
    ("vscode.conversationId", HarnessId::Cpv),
];

/// Environment variables a Harness sets to its Session's id when it spawns an MCP server, with
/// the text a client name holds when that Harness is the client.
const ENV_VARS: [(&str, HarnessId, &str); 4] = [
    ("CLAUDE_CODE_SESSION_ID", HarnessId::Cla, "claude"),
    ("AGENT_SESSION_ID", HarnessId::Gse, "goose"),
    ("QWEN_CODE_SESSION_ID", HarnessId::Qwn, "qwen"),
    ("COPILOT_AGENT_SESSION_ID", HarnessId::Cpc, "copilot"),
];

/// The Sessions a call comes from, as far as the host tells. Usually one, or none.
#[derive(Debug, Default)]
pub(crate) struct Calling(Vec<SessionKey>);

impl Calling {
    /// The calling session of a call with `meta`, made by `client`, to a server spawned in
    /// `env`. A `_meta` id wins over the environment. Of several environment variables, the
    /// one of the Harness `client` names is used; if none is, every one of them counts.
    pub(crate) fn of(env: &Env, meta: &JsonObject, client: Option<&Implementation>) -> Calling {
        let from_meta: Vec<SessionKey> = META_KEYS
            .iter()
            .filter_map(|(key, harness)| key_of(*harness, meta.get(*key)?.as_str()?))
            .collect();
        if !from_meta.is_empty() {
            return Calling(from_meta);
        }
        let from_env: Vec<(SessionKey, &str)> = ENV_VARS
            .iter()
            .filter_map(|(var, harness, name)| Some((key_of(*harness, env.var(var)?)?, *name)))
            .collect();
        let client = client.map(|c| c.name.to_lowercase()).unwrap_or_default();
        match from_env.iter().find(|(_, name)| client.contains(name)) {
            Some((key, _)) => Calling(vec![key.clone()]),
            None => Calling(from_env.into_iter().map(|(key, _)| key).collect()),
        }
    }

    /// Whether `key` is a calling session.
    pub(crate) fn is(&self, key: &SessionKey) -> bool {
        self.0.contains(key)
    }
}

fn key_of(harness: HarnessId, id: &str) -> Option<SessionKey> {
    let id = id.trim();
    (!id.is_empty()).then(|| SessionKey {
        harness,
        id: id.to_string(),
    })
}
