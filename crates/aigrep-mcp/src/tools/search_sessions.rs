//! `search_sessions`: the same `Query` the TUI builds (free text plus Facets), giving ranked
//! Sessions with their best Hits. Never capped (ADR 0002): `limit`, `hitsPerSession` and the
//! per-Hit text cut bound the size instead.

use std::ops::Range;

use aigrep_core::config::Config;
use aigrep_core::{
    time_of, tokenize, Error, Grouping, HarnessId, HitMessage, MatchMode, Query, Role, Sort,
    TokenKind,
};
use rmcp::handler::server::tool::schema_for_output;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock};
use rmcp::service::RequestContext;
use rmcp::{tool, tool_router, ErrorData, RoleServer};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::success;
use crate::calling::Calling;
use crate::index::{rfc3339, Envelope};
use crate::paging::Page;
use crate::session::{cut, CompactSession};
use crate::{paths, Server};

const MAX_LIMIT: usize = 50;
const MAX_HITS_PER_SESSION: usize = 10;

/// Characters of a Hit's Message `text` keeps, around its first match.
const HIT_TEXT: usize = 600;

/// Characters of Hit `text` a page holds: past it, each Hit keeps less than [`HIT_TEXT`], down
/// to [`MIN_HIT_TEXT`], so a full page (50 Sessions × 10 Hits) stays within the size limits.
const HIT_TEXT_BUDGET: usize = 30_000;
const MIN_HIT_TEXT: usize = 60;

/// Characters of a Hit the readable text shows, on one line; less when the page holds more than
/// [`HIT_LINES_BUDGET`] characters of them, down to [`MIN_HIT_LINE`].
const HIT_LINE: usize = 120;
const HIT_LINES_BUDGET: usize = 16_000;
const MIN_HIT_LINE: usize = 30;

/// `max`, or less so that `count` items share `budget`, but never under `min`.
fn width(max: usize, budget: usize, min: usize, count: usize) -> usize {
    (budget / count.max(1)).clamp(min, max)
}

fn default_limit() -> usize {
    10
}

fn default_hits_per_session() -> usize {
    3
}

#[derive(Debug, Default, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
enum Mode {
    /// Every term in one Message, any order; `"…"` for a phrase, `-term` to drop Sessions.
    #[default]
    Literal,
    /// The text is one regular expression.
    Regex,
    /// The text is one fuzzy pattern.
    Fuzzy,
}

#[derive(Debug, Default, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
enum Order {
    #[default]
    Relevance,
    Newest,
    Oldest,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct SearchSessionsIn {
    /// Free text to find in Messages. Empty or absent lists Sessions without Hits.
    #[serde(default)]
    text: Option<String>,
    /// How `text` matches.
    #[serde(default)]
    mode: Mode,
    /// Only these Harnesses (codes, as `list_sources` gives them: `cla`, `cdx`, …).
    #[serde(default)]
    harness: Vec<String>,
    /// Only Hits in Messages of these roles: `user`, `agent`, `tool`, `shell`, `diff`, `code`.
    #[serde(default)]
    role: Vec<String>,
    /// Only Sessions active since: a duration back from now (`12h`, `7d`, `2w`) or a date
    /// (`2026-11-01`, or RFC 3339). With neither `after` nor `before`, the user's default range
    /// (`[search] after` in config.toml) applies.
    #[serde(default)]
    after: Option<String>,
    /// Only Sessions active before: a duration back from now or a date, as `after`.
    #[serde(default)]
    before: Option<String>,
    /// Only Sessions whose project path contains this. `"."`, `./…`, `../…` and `~/…` are
    /// resolved first (`"."` is the directory the server runs in: the repo).
    #[serde(default)]
    project: Option<String>,
    /// Only Sessions whose git branch contains this.
    #[serde(default)]
    branch: Option<String>,
    /// Only Sessions that used a model whose name contains this.
    #[serde(default)]
    model: Option<String>,
    /// Session order.
    #[serde(default)]
    sort: Order,
    /// Sessions per page.
    #[serde(default = "default_limit")]
    #[schemars(range(min = 0, max = 50))]
    limit: usize,
    /// Sessions to skip, for the next page.
    #[serde(default)]
    offset: usize,
    /// Hits given per Session, its best ones.
    #[serde(default = "default_hits_per_session")]
    #[schemars(range(min = 0, max = 10))]
    hits_per_session: usize,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct SearchSessions {
    #[serde(flatten)]
    envelope: Envelope,
    /// Sessions that match, over every page.
    total: usize,
    offset: usize,
    /// Whether more Sessions follow this page.
    truncated: bool,
    /// In `sort` order.
    sessions: Vec<FoundSession>,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct FoundSession {
    #[serde(flatten)]
    session: CompactSession,
    /// Against the best Session of the search, which has 1 (3 decimals).
    relevance: f64,
    /// Every Hit the Session has.
    hit_count: usize,
    /// Its best Hits, in Message order.
    hits: Vec<FoundHit>,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct FoundHit {
    /// The Message's index in the Session, as `read_session` takes it for `offset`.
    msg_idx: u32,
    /// `user`, `agent`, `tool`, `shell`, `diff` or `code`.
    role: String,
    /// RFC 3339, when recorded.
    ts: Option<String>,
    model: Option<String>,
    /// The Message cut to 600 characters around the first match, `…` marking a cut (fewer,
    /// down to 60, when the page holds over 50 Hits).
    text: String,
    /// The matches in `text`, as `[start, end)` character offsets.
    ranges: Vec<[usize; 2]>,
}

#[tool_router(router = search_sessions_router, vis = "pub(crate)")]
impl Server {
    /// Searches every past AI coding Session on this machine, as aigrep's search does: free
    /// text (literal, regex or fuzzy) and filters, all combined with AND. Gives ranked
    /// Sessions, each with its best Hits, its Session reference for `read_session` and its
    /// resume command.
    #[tool(
        output_schema = schema_for_output::<SearchSessions>(),
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn search_sessions(
        &self,
        Parameters(input): Parameters<SearchSessionsIn>,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, ErrorData> {
        let env = self.index.env().clone();
        let calling = Calling::of(&env, &ctx.meta.0 .0, ctx.client_info().as_ref());
        let text = match query_text(&env, &input) {
            Ok(text) => text,
            Err(hint) => return refuse(hint),
        };
        let mode = match input.mode {
            Mode::Literal => MatchMode::Literal,
            Mode::Regex => MatchMode::Regex,
            Mode::Fuzzy => MatchMode::Fuzzy,
        };
        let sort = match input.sort {
            Order::Relevance => Sort::Relevance,
            Order::Newest => Sort::Newest,
            Order::Oldest => Sort::Oldest,
        };
        let (after, before) = (input.after.clone(), input.before.clone());
        let (offset, limit, per_session) = (input.offset, input.limit, input.hits_per_session);
        let (envelope, answer) = self
            .index
            .read(move |core, now| {
                if let (Some(a), Some(b)) = (&after, &before) {
                    if let (Some(at), Some(bt)) = (time_of(a, now), time_of(b, now)) {
                        if bt < at {
                            return Ok(Err(format!(
                                "`before` ({b}) is earlier than `after` ({a}), so nothing can \
                                 match: swap them, or drop one"
                            )));
                        }
                    }
                }
                let query = Query::new(text, mode)
                    .with_settings(&Config::read(core.env()))
                    .with_sort(sort)
                    .with_grouping(Grouping::None)
                    .with_max_hits(None);
                let search = match core.search_at(&query, now) {
                    Ok(search) => search,
                    Err(Error::InvalidRegex(e)) => {
                        return Ok(Err(format!(
                            "`text` is not a valid regex ({e}). Fix the pattern, or search it \
                             with mode \"literal\""
                        )))
                    }
                    Err(e) => return Err(e),
                };
                let all: Vec<_> = search
                    .groups
                    .into_iter()
                    .flat_map(|g| g.sessions)
                    .filter(|found| !calling.is(&found.session.key))
                    .collect();
                let page = Page::of(all, offset, limit, MAX_LIMIT);
                let per_session = per_session.min(MAX_HITS_PER_SESSION);
                let hits = page
                    .items
                    .iter()
                    .map(|f| f.hits.len().min(per_session))
                    .sum();
                let cut_at = width(HIT_TEXT, HIT_TEXT_BUDGET, MIN_HIT_TEXT, hits);
                page.try_map(|found| {
                    Ok::<_, Error>(FoundSession {
                        session: CompactSession::of(core, &found.session)?,
                        relevance: (f64::from(found.relevance) * 1000.0).round() / 1000.0,
                        hit_count: found.hit_count,
                        hits: best(found.hits, per_session, cut_at),
                    })
                })
                .map(Ok)
            })
            .await?;
        let page = match answer {
            Ok(page) => page,
            Err(hint) => return refuse(hint),
        };

        let mut blocks = vec![match page.total {
            0 => "No Session matches.".to_string(),
            1 => "1 Session matches:".to_string(),
            n => format!("{n} Sessions match, {}:", order_name(input.sort)),
        }];
        let hits = page.items.iter().map(|f| f.hits.len()).sum();
        let line = width(HIT_LINE, HIT_LINES_BUDGET, MIN_HIT_LINE, hits);
        blocks.extend(page.items.iter().map(|found| block(&env, found, line)));
        blocks.extend(page.footer());
        let out = SearchSessions {
            envelope,
            total: page.total,
            offset: page.offset,
            truncated: page.truncated,
            sessions: page.items,
        };
        success(blocks.join("\n\n"), &out)
    }
}

/// An `isError` result whose text is `hint`: how to fix the call. It never quotes a transcript.
fn refuse(hint: String) -> Result<CallToolResult, ErrorData> {
    Ok(CallToolResult::error(vec![ContentBlock::text(hint)]))
}

/// The query text the TUI would hold: the free text, then one Facet per filter given. A filter
/// that would not parse is refused with a hint, as the headless CLI refuses a bad token.
fn query_text(env: &aigrep_core::Env, input: &SearchSessionsIn) -> Result<String, String> {
    let mut text = input.text.clone().unwrap_or_default();
    let mut facet = |key: &str, values: &[String]| {
        if !values.is_empty() {
            text += &format!(" {key}:{}", values.join(","));
        }
    };
    for code in &input.harness {
        if HarnessId::from_code(&code.to_lowercase()).is_none() {
            let valid: Vec<&str> = HarnessId::ALL.iter().map(|h| h.code()).collect();
            return Err(format!(
                "`{code}` is not a harness code. Valid codes: {}",
                valid.join(", ")
            ));
        }
    }
    facet("harness", &input.harness);
    for role in &input.role {
        if Role::from_name(&role.to_lowercase()).is_none() {
            let valid: Vec<&str> = Role::ALL.iter().map(|r| r.name()).collect();
            return Err(format!(
                "`{role}` is not a role. Valid roles: {}",
                valid.join(", ")
            ));
        }
    }
    facet("role", &input.role);
    for (key, value) in [("after", &input.after), ("before", &input.before)] {
        if let Some(value) = value {
            if time_of(value, chrono::Utc::now()).is_none() {
                return Err(format!(
                    "`{key}` ({value}) is neither a duration back from now (12h, 7d, 2w) nor a \
                     date (2026-11-01, or RFC 3339)"
                ));
            }
            facet(key, std::slice::from_ref(value));
        }
    }
    let project = input.project.as_deref().map(|p| {
        let path_like =
            p == "." || p == "~" || ["./", "../", "~/"].iter().any(|s| p.starts_with(s));
        if path_like {
            paths::resolve(env, p).display().to_string()
        } else {
            p.to_string()
        }
    });
    for (key, value) in [
        ("project", &project),
        ("branch", &input.branch),
        ("model", &input.model),
    ] {
        if let Some(value) = value.as_deref().map(|v| v.replace('"', "")) {
            if !value.is_empty() {
                text += &format!(" {key}:\"{value}\"");
            }
        }
    }

    let mode = match input.mode {
        Mode::Literal => MatchMode::Literal,
        Mode::Regex => MatchMode::Regex,
        Mode::Fuzzy => MatchMode::Fuzzy,
    };
    for token in tokenize(&text, mode) {
        if let TokenKind::Invalid { reason } = token.kind {
            return Err(format!(
                "`text` has `{}`, which reads as a filter: {reason}. Filters have their own \
                 inputs (harness, role, after, before, project, branch, model); put a term in \
                 double quotes to search it as text",
                &text[token.span]
            ));
        }
    }
    Ok(text)
}

fn order_name(order: Order) -> &'static str {
    match order {
        Order::Relevance => "best first",
        Order::Newest => "newest first",
        Order::Oldest => "oldest first",
    }
}

/// The `n` best-scored of `hits`, in Message order, each cut to `cut_at` characters.
fn best(mut hits: Vec<HitMessage>, n: usize, cut_at: usize) -> Vec<FoundHit> {
    hits.sort_by(|a, b| b.hit.score.total_cmp(&a.hit.score));
    hits.truncate(n);
    hits.sort_by_key(|h| h.hit.msg_idx);
    hits.into_iter()
        .map(|h| {
            let (text, ranges) = around(&h.text, &h.hit.ranges, cut_at);
            FoundHit {
                msg_idx: h.hit.msg_idx,
                role: h.role.name().to_string(),
                ts: h.ts.map(rfc3339),
                model: h.model,
                text,
                ranges,
            }
        })
        .collect()
}

/// `text` cut to at most `width` characters around the first of `ranges` (byte offsets),
/// `…` marking each cut, with the ranges as character offsets into the cut text.
fn around(text: &str, ranges: &[Range<usize>], width: usize) -> (String, Vec<[usize; 2]>) {
    let starts: Vec<usize> = text.char_indices().map(|(at, _)| at).collect();
    let len = starts.len();
    let char_at = |byte: usize| starts.partition_point(|&at| at < byte);
    let byte_at = |char: usize| starts.get(char).copied().unwrap_or(text.len());
    let first = ranges.first().map_or(0, |r| char_at(r.start));
    let (from, to) = if len <= width {
        (0, len)
    } else {
        let keep = width - 2; // room for both marks
        match first.saturating_sub(keep / 4).min(len - keep) {
            0 => (0, width - 1),                                    // only the end is cut
            from if from == len - keep => (len - (width - 1), len), // only the start
            from => (from, from + keep),
        }
    };
    let lead = usize::from(from > 0);
    let mut out = String::with_capacity(byte_at(to) - byte_at(from) + 6);
    if from > 0 {
        out.push('…');
    }
    out.push_str(&text[byte_at(from)..byte_at(to)]);
    if to < len {
        out.push('…');
    }
    let ranges = ranges
        .iter()
        .filter_map(|r| {
            let (start, end) = (char_at(r.start).max(from), char_at(r.end).min(to));
            (start < end).then(|| [start - from + lead, end - from + lead])
        })
        .collect();
    (out, ranges)
}

/// A Session as the readable text gives it: its line with the Hit count, one line per Hit,
/// then its resume command. A Hit line shows `line` characters of the Hit.
fn block(env: &aigrep_core::Env, found: &FoundSession, line: usize) -> String {
    let s = &found.session;
    let mut head = s.head(env);
    match found.hit_count {
        0 => {}
        1 => head.push("1 hit".into()),
        n => head.push(format!("{n} hits")),
    }
    head.extend(s.title_and_parent());
    let mut lines = vec![head.join(" · ")];
    for hit in &found.hits {
        let one_line = hit.text.split_whitespace().collect::<Vec<_>>().join(" ");
        let at = hit.ranges.first().map_or(0, |r| r[0]);
        let shown = window(&one_line, at, line);
        let glyph = Role::from_name(&hit.role).map_or("·", Role::glyph);
        lines.push(format!("  {glyph} \"{shown}\""));
    }
    lines.push(format!("  {}", s.resume_shown()));
    lines.join("\n")
}

/// `line` cut to `width` characters around character `at`.
fn window(line: &str, at: usize, width: usize) -> String {
    let len = line.chars().count();
    if len <= width {
        return line.to_string();
    }
    let from = at.saturating_sub(width / 4).min(len - width);
    let rest: String = line.chars().skip(from).collect();
    let shown = cut(&rest, width);
    if from > 0 && !shown.starts_with('…') {
        format!("…{shown}")
    } else {
        shown
    }
}
