//! The session model shared by adapters, the index and queries (the plan's *Data model*).

use std::ops::Range;
use std::path::PathBuf;

use chrono::{DateTime, Utc};
use serde::Serialize;

/// A harness, identified by its fixed 3-letter code. Declared in the adapter table's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum HarnessId {
    Cla,
    Cdx,
    Agy,
    Cpc,
    Cpv,
    Grk,
    Vib,
    Cur,
    Dvn,
    Kir,
    Zed,
    Opc,
    Aid,
    Cln,
    Fdr,
    Qwn,
    Kil,
    Gse,
    Cnt,
}

impl HarnessId {
    /// `Claude Code`, from the adapter table (the code for an unregistered harness).
    pub fn name(self) -> &'static str {
        crate::adapters::registry()
            .iter()
            .map(|a| a.info())
            .find(|i| i.id == self)
            .map_or(self.code(), |i| i.name)
    }

    pub const ALL: [HarnessId; 19] = [
        HarnessId::Cla,
        HarnessId::Cdx,
        HarnessId::Agy,
        HarnessId::Cpc,
        HarnessId::Cpv,
        HarnessId::Grk,
        HarnessId::Vib,
        HarnessId::Cur,
        HarnessId::Dvn,
        HarnessId::Kir,
        HarnessId::Zed,
        HarnessId::Opc,
        HarnessId::Aid,
        HarnessId::Cln,
        HarnessId::Fdr,
        HarnessId::Qwn,
        HarnessId::Kil,
        HarnessId::Gse,
        HarnessId::Cnt,
    ];

    /// The 3-letter code, e.g. `cla`.
    pub fn code(self) -> &'static str {
        match self {
            HarnessId::Cla => "cla",
            HarnessId::Cdx => "cdx",
            HarnessId::Agy => "agy",
            HarnessId::Cpc => "cpc",
            HarnessId::Cpv => "cpv",
            HarnessId::Grk => "grk",
            HarnessId::Vib => "vib",
            HarnessId::Cur => "cur",
            HarnessId::Dvn => "dvn",
            HarnessId::Kir => "kir",
            HarnessId::Zed => "zed",
            HarnessId::Opc => "opc",
            HarnessId::Aid => "aid",
            HarnessId::Cln => "cln",
            HarnessId::Fdr => "fdr",
            HarnessId::Qwn => "qwn",
            HarnessId::Kil => "kil",
            HarnessId::Gse => "gse",
            HarnessId::Cnt => "cnt",
        }
    }

    pub fn from_code(code: &str) -> Option<HarnessId> {
        HarnessId::ALL.into_iter().find(|h| h.code() == code)
    }
}

/// How completely and reliably aigrep reads a harness (reading only, not resume).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Support {
    Full,
    Partial,
    Experimental,
}

impl Support {
    pub const ALL: [Support; 3] = [Support::Full, Support::Partial, Support::Experimental];

    /// `full`, `partial` or `experimental`, as `aigrep sources` prints it.
    pub fn name(self) -> &'static str {
        match self {
            Support::Full => "full",
            Support::Partial => "partial",
            Support::Experimental => "experimental",
        }
    }
}

/// The vendor grouping that decides a harness's chip colours.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Family {
    Anthropic,
    OpenAi,
    Google,
    GitHub,
    XAi,
    Mistral,
    Editors,
    Oss,
}

impl Family {
    /// The family as `aigrep sources --json` gives it: `anthropic`, `openai`, …
    pub fn name(self) -> &'static str {
        match self {
            Family::Anthropic => "anthropic",
            Family::OpenAi => "openai",
            Family::Google => "google",
            Family::GitHub => "github",
            Family::XAi => "xai",
            Family::Mistral => "mistral",
            Family::Editors => "editors",
            Family::Oss => "oss",
        }
    }
}

/// What a message is. Every message has exactly one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    User,
    Agent,
    Tool,
    Shell,
    Diff,
    Code,
}

impl Role {
    pub const ALL: [Role; 6] = [
        Role::User,
        Role::Agent,
        Role::Tool,
        Role::Shell,
        Role::Diff,
        Role::Code,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Role::User => "user",
            Role::Agent => "agent",
            Role::Tool => "tool",
            Role::Shell => "shell",
            Role::Diff => "diff",
            Role::Code => "code",
        }
    }

    pub fn from_name(name: &str) -> Option<Role> {
        Role::ALL.into_iter().find(|r| r.name() == name)
    }

    /// The glyph shown in front of a message: `▸ ◇ ⚙ $ ± ‹›`.
    pub fn glyph(self) -> &'static str {
        match self {
            Role::User => "▸",
            Role::Agent => "◇",
            Role::Tool => "⚙",
            Role::Shell => "$",
            Role::Diff => "±",
            Role::Code => "‹›",
        }
    }
}

/// Static facts about one harness. The registry holds one per adapter, in table order.
#[derive(Debug)]
pub struct AdapterInfo {
    pub id: HarnessId,
    pub name: &'static str,
    pub family: Family,
    pub support: Support,
    pub stores: &'static [StoreDesc],
}

/// One store of a harness (a harness can have several generations or surfaces).
#[derive(Debug)]
pub struct StoreDesc {
    /// `"cli"`, `"ide"`, `"legacy"`, …; recorded on each session as `Session::store`.
    pub id: &'static str,
    /// Shown in Sources.
    pub label: &'static str,
    /// Which copy of a duplicated session wins (higher wins).
    pub priority: u8,
    pub resume: ResumeSpec,
}

#[derive(Debug)]
pub enum ResumeSpec {
    /// `template` uses the `{id}`, `{project}` and `{source_path}` placeholders.
    Command {
        template: &'static str,
        from_project: bool,
    },
    Unavailable {
        reason: &'static str,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct SessionKey {
    pub harness: HarnessId,
    pub id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum SessionKind {
    Main,
    Subagent,
}

impl SessionKind {
    pub(crate) fn name(self) -> &'static str {
        match self {
            SessionKind::Main => "main",
            SessionKind::Subagent => "subagent",
        }
    }
}

/// One conversation with a harness, as an adapter read it from one store file.
#[derive(Debug, Clone, Serialize)]
pub struct Session {
    pub key: SessionKey,
    /// Aider's ids are made up by aigrep.
    pub synthetic_id: bool,
    /// `StoreDesc::id` of the store this copy came from.
    pub store: &'static str,
    pub source_path: PathBuf,
    /// `None` means "(no project)", never an orphan.
    pub project: Option<PathBuf>,
    pub title: Option<String>,
    pub branch: Option<String>,
    /// Distinct models, most used first.
    pub models: Vec<String>,
    pub started: DateTime<Utc>,
    pub updated: DateTime<Utc>,
    pub kind: SessionKind,
    pub parent: Option<SessionKey>,
    pub forked_from: Option<SessionKey>,
    pub imported_from: Option<SessionKey>,
    /// Why the store's resume command is off for this session.
    pub resume_off: Option<String>,
    pub messages: Vec<Message>,
}

/// One turn of a session, with exactly one role.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Message {
    pub idx: u32,
    pub role: Role,
    pub ts: Option<DateTime<Utc>>,
    pub model: Option<String>,
    pub text: String,
    pub lang: Option<String>,
    pub files: Vec<PathBuf>,
}

/// One message that matches a query, with the byte ranges of the matched text.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Hit {
    pub session: SessionKey,
    pub msg_idx: u32,
    pub ranges: Vec<Range<usize>>,
    pub score: f32,
    /// In semantic mode, the byte range of the message text whose vector matched best (a long
    /// message is embedded in overlapping chunks); `None` in the other modes.
    #[serde(skip)]
    pub best_chunk: Option<Range<usize>>,
    /// In semantic mode, how close in meaning the message is to the Query (its best chunk's
    /// cosine similarity, clamped to 0–1); `None` in the other modes, and for a message matched
    /// only literally that has no vector (a tool message).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub similarity: Option<f32>,
}
