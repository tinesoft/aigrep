//! A Session as every list tool gives it: the `"<harness code>:<session id>"` reference, the
//! compact session and its one-line text.

use aigrep_core::actions::{self, Resume};
use aigrep_core::{Aigrep, Env, HarnessId, SessionKey, SessionKind, SessionSummary};
use schemars::JsonSchema;
use serde::Serialize;

use crate::index::rfc3339;
use crate::paths;

/// `"<harness code>:<session id>"`, synthetic ids included.
pub(crate) fn reference(key: &SessionKey) -> String {
    format!("{}:{}", key.harness.code(), key.id)
}

/// The key a reference names. The id is everything after the first `:`, so it keeps any later
/// colons. The error is a hint for fixing the call; it quotes only the reference.
pub(crate) fn parse_reference(reference: &str) -> Result<SessionKey, String> {
    let shape = "a session reference is \"<harness code>:<session id>\", e.g. \"cla:3f2a9c1e-…\", \
                 as search_sessions and sessions_for_file print it";
    let Some((code, id)) = reference.split_once(':') else {
        return Err(format!("`{reference}` is not a session reference: {shape}"));
    };
    if id.is_empty() {
        return Err(format!("`{reference}` has no session id: {shape}"));
    }
    let Some(harness) = HarnessId::from_code(code) else {
        let valid: Vec<&str> = HarnessId::ALL.iter().map(|h| h.code()).collect();
        return Err(format!(
            "`{code}` is not a harness code. Valid codes: {}",
            valid.join(", ")
        ));
    };
    Ok(SessionKey {
        harness,
        id: id.to_string(),
    })
}

/// A Session in a list.
#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CompactSession {
    /// The session reference, `"<harness code>:<session id>"`, as `read_session` takes it.
    pub session: String,
    /// Harness code (`cla`, `cdx`, …).
    pub harness: String,
    pub harness_name: String,
    /// The project folder, or null when none was recorded.
    pub project: Option<String>,
    /// Whether the project folder no longer exists.
    pub orphan: bool,
    pub title: Option<String>,
    /// Git branch, when recorded.
    pub branch: Option<String>,
    /// Models used, most used first.
    pub models: Vec<String>,
    /// RFC 3339.
    pub started: String,
    /// RFC 3339.
    pub updated: String,
    pub kind: Kind,
    /// The parent Session's reference, for a subagent.
    pub parent: Option<String>,
    /// The command that resumes it (a subagent: its parent), for the user to run; null when it
    /// can't resume.
    pub resume: Option<String>,
    /// Why `resume` is null.
    pub resume_off: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Kind {
    Session,
    Subagent,
}

impl CompactSession {
    /// `s` for a list. A subagent's `resume` is its parent's, looked up in `core`.
    pub fn of(core: &Aigrep, s: &SessionSummary) -> aigrep_core::Result<Self> {
        let (resume, resume_off) = match resume(core, s)? {
            Ok(command) => (Some(command), None),
            Err(why) => (None, Some(why)),
        };
        let subagent = s.kind == SessionKind::Subagent;
        Ok(CompactSession {
            session: reference(&s.key),
            harness: s.key.harness.code().to_string(),
            harness_name: s.harness_name().to_string(),
            project: s.project.as_ref().map(|p| p.display().to_string()),
            orphan: s
                .project
                .as_deref()
                .is_some_and(|p| p.is_absolute() && !p.exists()),
            title: s.title.clone(),
            branch: s.branch.clone(),
            models: s.models.clone(),
            started: rfc3339(s.started),
            updated: rfc3339(s.updated),
            kind: if subagent {
                Kind::Subagent
            } else {
                Kind::Session
            },
            parent: s.parent.as_ref().map(reference),
            resume,
            resume_off,
        })
    }

    /// One line: reference, Harness, Project, branch, last update (UTC), title, then the
    /// subagent's parent and the resume command or why there is none.
    pub fn line(&self, env: &Env) -> String {
        let mut parts = self.head(env);
        parts.extend(self.title_and_parent());
        parts.push(self.resume_shown());
        parts.join(" · ")
    }

    /// Reference, Harness, Project, branch and last update (UTC): how a line starts.
    pub fn head(&self, env: &Env) -> Vec<String> {
        let mut parts = vec![self.session.clone(), self.harness_name.clone()];
        parts.push(self.project_shown(env));
        if let Some(branch) = &self.branch {
            parts.push(format!("⎇ {branch}"));
        }
        parts.push(minutes(&self.updated));
        parts
    }

    /// The quoted title and the subagent's parent, when there are.
    pub fn title_and_parent(&self) -> Vec<String> {
        let mut parts = vec![];
        if let Some(title) = &self.title {
            let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
            parts.push(format!("\"{}\"", cut(&title, TITLE)));
        }
        if let Some(parent) = &self.parent {
            parts.push(format!("↳ subagent of {parent}"));
        }
        parts
    }

    /// `read_session`'s header: reference, Harness, Project, branch and dates, then the title
    /// and the resume command (or why there is none), one per line.
    pub fn header(&self, env: &Env) -> String {
        let mut first = vec![self.session.clone(), self.harness_name.clone()];
        first.push(self.project_shown(env));
        if let Some(branch) = &self.branch {
            first.push(format!("⎇ {branch}"));
        }
        first.push(format!(
            "{} → {}",
            minutes(&self.started),
            minutes(&self.updated)
        ));
        let mut lines = vec![first.join(" · ")];
        if let Some(title) = &self.title {
            let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
            lines.push(format!("\"{}\"", cut(&title, TITLE)));
        }
        if let Some(parent) = &self.parent {
            lines.push(format!("↳ subagent of {parent}"));
        }
        lines.push(self.resume_shown());
        lines.join("\n")
    }

    /// The Project with `~` for the home, `(gone)` when orphaned.
    fn project_shown(&self, env: &Env) -> String {
        match &self.project {
            Some(p) => {
                let shown = paths::display(env, std::path::Path::new(p));
                if self.orphan {
                    format!("{shown} (gone)")
                } else {
                    shown
                }
            }
            None => "(no project)".into(),
        }
    }

    /// `resume: <command>`, or why there is none.
    pub fn resume_shown(&self) -> String {
        match (&self.resume, &self.resume_off) {
            (Some(command), _) => format!("resume: {command}"),
            (None, Some(why)) => format!("no resume: {why}"),
            (None, None) => "no resume".into(),
        }
    }
}

/// Characters of a title a line keeps.
const TITLE: usize = 80;

/// The resume command of `s`, or why there is none. A subagent resumes its parent.
fn resume(core: &Aigrep, s: &SessionSummary) -> aigrep_core::Result<Result<String, String>> {
    let parent;
    let target = if s.kind == SessionKind::Subagent || s.parent.is_some() {
        parent = match &s.parent {
            Some(key) => core.session(key)?,
            None => None,
        };
        match &parent {
            Some(p) => p,
            None => return Ok(Err("subagent · its parent session isn't indexed".into())),
        }
    } else {
        s
    };
    Ok(match Resume::of(target) {
        Resume::Command { template, .. } => actions::resume_argv(template, target)
            .map(|argv| actions::command_line(&argv))
            .map_err(|e| format!("bad resume command · {e}")),
        Resume::Off(why) => Err(why),
    })
}

/// `2026-11-02T14:09:00Z` as `2026-11-02 14:09`.
pub(crate) fn minutes(rfc3339: &str) -> String {
    rfc3339.get(..16).unwrap_or(rfc3339).replacen('T', " ", 1)
}

/// `text` cut to `max` characters, `…` marking a cut.
pub(crate) fn cut(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.to_string(),
    }
}
