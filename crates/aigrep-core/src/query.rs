//! Queries over the index: candidates from FTS5 (or a scan), facets, hit ranges and relevance.
//!
//! Hit ranges are computed here, in Rust, for the current match mode, by one [`Matcher`]: the
//! results, the reader and `--json` all get their ranges from it.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Local, TimeZone, Utc};
use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Utf32Str};
use regex::{Regex, RegexBuilder};
use regex_syntax::hir::{Hir, HirKind};
use rusqlite::{Connection, Row};
use serde::Serialize;
use unicode_segmentation::UnicodeSegmentation;

use crate::model::{HarnessId, Hit, Role, SessionKey, SessionKind};
use crate::parse::{parse, unquote, Facet, FacetKey, FacetValue, MatchMode, Parsed};
use crate::{Error, Result};

/// How sessions are ordered inside a group.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Sort {
    #[default]
    Relevance,
    Newest,
    Oldest,
}

/// How sessions are grouped. Groups are ordered by hit count.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Grouping {
    #[default]
    Harness,
    Project,
    /// By the local day a session was last updated.
    Day,
    None,
}

/// What the user searches for, and how the results are shaped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Query {
    pub text: String,
    pub mode: MatchMode,
    pub sort: Sort,
    pub grouping: Grouping,
    /// Keep only the first sessions, in sort order.
    pub limit: Option<usize>,
}

impl Query {
    pub fn new(text: impl Into<String>, mode: MatchMode) -> Self {
        Query {
            text: text.into(),
            mode,
            sort: Sort::default(),
            grouping: Grouping::default(),
            limit: None,
        }
    }

    /// Literal mode: every term must appear in one message, in any order, ignoring case.
    pub fn literal(text: impl Into<String>) -> Self {
        Query::new(text, MatchMode::Literal)
    }

    pub fn with_sort(mut self, sort: Sort) -> Self {
        self.sort = sort;
        self
    }

    pub fn with_grouping(mut self, grouping: Grouping) -> Self {
        self.grouping = grouping;
        self
    }

    pub fn with_limit(mut self, limit: Option<usize>) -> Self {
        self.limit = limit;
        self
    }
}

/// A session's fields without its messages, as shown in results.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SessionSummary {
    pub key: SessionKey,
    pub synthetic_id: bool,
    pub store: String,
    pub source_path: PathBuf,
    pub project: Option<PathBuf>,
    pub title: Option<String>,
    pub branch: Option<String>,
    pub models: Vec<String>,
    pub started: DateTime<Utc>,
    pub updated: DateTime<Utc>,
    pub kind: SessionKind,
    pub parent: Option<SessionKey>,
    pub resume_off: Option<String>,
}

/// A hit together with the message it points at.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HitResult {
    pub hit: Hit,
    pub role: Role,
    pub ts: Option<DateTime<Utc>>,
    pub model: Option<String>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SessionResult {
    pub session: SessionSummary,
    /// Normalised against the best session in the results: the best is `1.0`.
    pub relevance: f32,
    /// In message order.
    pub hits: Vec<HitResult>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ResultGroup {
    /// Set when grouping by harness.
    pub harness: Option<HarnessId>,
    /// The harness code, the project path (or `(no project)`), the day, or `all`.
    pub label: String,
    pub hit_count: usize,
    /// In the query's sort order.
    pub sessions: Vec<SessionResult>,
}

/// Groups ordered by hit count.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct SearchResults {
    pub groups: Vec<ResultGroup>,
    pub hit_count: usize,
    pub session_count: usize,
}

/// Terms shorter than this can't use the trigram index, so they are matched by a scan.
const TRIGRAM: usize = 3;

/// Finds hit ranges in one message for the current match mode.
enum Matcher {
    /// Lowercased terms and phrases, all required.
    Literal(Vec<String>),
    Regex(Regex),
    Fuzzy(Box<Pattern>, Box<nucleo_matcher::Matcher>),
}

impl Matcher {
    /// Sorted, merged byte ranges and a score (nucleo's in fuzzy mode, else 1), or `None` when
    /// the message doesn't match.
    fn find(&mut self, text: &str) -> Option<(Vec<Range<usize>>, f32)> {
        match self {
            Matcher::Literal(terms) => literal_ranges(text, terms).map(|r| (r, 1.0)),
            Matcher::Regex(re) => {
                let ranges: Vec<_> = re
                    .find_iter(text)
                    .map(|m| m.range())
                    .filter(|r| !r.is_empty())
                    .collect();
                (!ranges.is_empty()).then(|| (merge(ranges), 1.0))
            }
            Matcher::Fuzzy(pattern, matcher) => {
                let mut indices = vec![];
                // Non-ASCII text is matched per grapheme, so indices count graphemes.
                let graphemes: Vec<Range<usize>>;
                let chars: Vec<char>;
                let haystack = if text.is_ascii() {
                    graphemes = vec![];
                    Utf32Str::Ascii(text.as_bytes())
                } else {
                    graphemes = text
                        .grapheme_indices(true)
                        .map(|(at, g)| at..at + g.len())
                        .collect();
                    chars = graphemes
                        .iter()
                        .map(|r| text[r.clone()].chars().next().unwrap_or(' '))
                        .collect();
                    Utf32Str::Unicode(&chars)
                };
                let score = pattern.indices(haystack, matcher, &mut indices)?;
                indices.sort_unstable();
                indices.dedup();
                let ranges = indices
                    .into_iter()
                    .map(|i| {
                        let i = i as usize;
                        if text.is_ascii() {
                            i..i + 1
                        } else {
                            graphemes[i].clone()
                        }
                    })
                    .collect();
                Some((merge(ranges), score as f32))
            }
        }
    }
}

/// How a query finds candidates and scores sessions.
struct Plan {
    matcher: Matcher,
    /// FTS5 MATCH expression; `None` scans every message.
    fts: Option<String>,
    /// Literal mode: lowercased terms whose sessions are dropped.
    excludes: Vec<String>,
    /// A session's score is its best hit's (bm25, nucleo) rather than its hit count.
    best_hit: bool,
}

fn plan(text: &str, parsed: &Parsed, mode: MatchMode) -> Result<Option<Plan>> {
    match mode {
        MatchMode::Literal => {
            let mut includes = vec![];
            let mut excludes = vec![];
            for span in parsed.free_text() {
                let token = &text[span];
                let (list, term) = match token.strip_prefix('-') {
                    Some(rest) if !rest.is_empty() => (&mut excludes, rest),
                    _ => (&mut includes, token),
                };
                let term = unquote(term).to_lowercase();
                if !term.is_empty() {
                    list.push(term);
                }
            }
            if includes.is_empty() {
                return Ok(None);
            }
            let fts = fts_expr(includes.iter().map(String::as_str));
            Ok(Some(Plan {
                best_hit: fts.is_some(),
                matcher: Matcher::Literal(includes),
                fts,
                excludes,
            }))
        }
        MatchMode::Regex => {
            let pattern = regex_pattern(text, parsed);
            if pattern.trim().is_empty() {
                return Ok(None);
            }
            let re = RegexBuilder::new(&pattern)
                .case_insensitive(true)
                .build()
                .map_err(|e| Error::InvalidRegex(e.to_string()))?;
            let literals = required_literals(&pattern);
            Ok(Some(Plan {
                matcher: Matcher::Regex(re),
                fts: fts_expr(literals.iter().map(String::as_str)),
                excludes: vec![],
                best_hit: false,
            }))
        }
        MatchMode::Fuzzy => {
            let atoms: Vec<&str> = parsed.free_text().map(|s| &text[s]).collect();
            if atoms.is_empty() {
                return Ok(None);
            }
            let pattern =
                Pattern::parse(&atoms.join(" "), CaseMatching::Ignore, Normalization::Smart);
            Ok(Some(Plan {
                matcher: Matcher::Fuzzy(
                    Box::new(pattern),
                    Box::new(nucleo_matcher::Matcher::new(Config::DEFAULT)),
                ),
                fts: None,
                excludes: vec![],
                best_hit: true,
            }))
        }
    }
}

/// `"t1" AND "t2"` over the terms the trigram index can find; `None` when there are none.
fn fts_expr<'a>(terms: impl Iterator<Item = &'a str>) -> Option<String> {
    let indexed: Vec<String> = terms
        .filter(|t| t.chars().count() >= TRIGRAM)
        .map(|t| format!("\"{}\"", t.replace('"', "\"\"")))
        .collect();
    (!indexed.is_empty()).then(|| indexed.join(" AND "))
}

/// The free text as one pattern: original spacing between adjacent text tokens, one space where
/// a facet was taken out.
fn regex_pattern(text: &str, parsed: &Parsed) -> String {
    let mut pattern = String::new();
    let mut last_end: Option<usize> = None;
    for token in &parsed.tokens {
        if token.kind != crate::parse::TokenKind::Text {
            if !pattern.is_empty() {
                last_end = None;
            }
            continue;
        }
        if !pattern.is_empty() {
            match last_end {
                Some(end) => pattern.push_str(&text[end..token.span.start]),
                None => pattern.push(' '),
            }
        }
        pattern.push_str(&text[token.span.clone()]);
        last_end = Some(token.span.end);
    }
    pattern
}

/// Literal strings every match of `pattern` must contain (the trigram prefilter).
fn required_literals(pattern: &str) -> Vec<String> {
    fn walk(hir: &Hir, out: &mut Vec<String>) {
        match hir.kind() {
            HirKind::Literal(lit) => {
                if let Ok(s) = std::str::from_utf8(&lit.0) {
                    out.push(s.to_owned());
                }
            }
            HirKind::Concat(items) => items.iter().for_each(|h| walk(h, out)),
            HirKind::Capture(cap) => walk(&cap.sub, out),
            _ => {}
        }
    }
    let mut out = vec![];
    if let Ok(hir) = regex_syntax::parse(pattern) {
        walk(&hir, &mut out);
    }
    out
}

const SESSION_COLS: &str = "s.id, s.harness, s.sid, s.synthetic_id, s.store, s.source_path,
    s.project, s.title, s.branch, s.models, s.started, s.updated, s.kind, s.parent, s.resume_off";
const SESSION_COL_COUNT: usize = 15;

pub(crate) fn search(
    conn: &Connection,
    query: &Query,
    now: DateTime<Utc>,
) -> Result<SearchResults> {
    let parsed = parse(&query.text, query.mode);
    let Some(mut plan) = plan(&query.text, &parsed, query.mode)? else {
        return Ok(SearchResults::default());
    };
    let excluded = excluded_sessions(conn, &plan.excludes)?;

    let select = format!("SELECT {SESSION_COLS}, m.idx, m.role, m.ts, m.model, m.text");
    let mut rows: Vec<(Candidate, Option<f32>)> = vec![];
    match &plan.fts {
        None => {
            let sql = format!(
                "{select} FROM messages m JOIN sessions s ON s.id = m.session WHERE s.visible = 1"
            );
            let mut stmt = conn.prepare(&sql)?;
            let found = stmt.query_map([], |r| Ok((Candidate::from_row(r)?, None)))?;
            for row in found {
                rows.push(row?);
            }
        }
        Some(expr) => {
            let sql = format!(
                "{select}, bm25(messages_fts) FROM messages_fts
                 JOIN messages m ON m.id = messages_fts.rowid JOIN sessions s ON s.id = m.session
                 WHERE messages_fts MATCH ?1 AND s.visible = 1"
            );
            let mut stmt = conn.prepare(&sql)?;
            let found = stmt.query_map([expr], |r| {
                let bm25: f64 = r.get(SESSION_COL_COUNT + 5)?;
                Ok((Candidate::from_row(r)?, Some(-bm25 as f32)))
            })?;
            for row in found {
                rows.push(row?);
            }
        }
    }

    let session_facets: Vec<&Facet> = parsed
        .facets
        .iter()
        .filter(|f| f.key != FacetKey::Role)
        .collect();
    let role_facets: Vec<&Facet> = parsed
        .facets
        .iter()
        .filter(|f| f.key == FacetKey::Role)
        .collect();
    let mut admitted: HashMap<i64, bool> = HashMap::new();
    let mut sessions: HashMap<i64, SessionResult> = HashMap::new();
    for (c, bm25) in rows {
        if excluded.contains(&c.session_row) {
            continue;
        }
        let ok = *admitted.entry(c.session_row).or_insert_with(|| {
            session_facets
                .iter()
                .all(|f| session_matches(f, &c.summary, now) != f.negated)
        });
        if !ok
            || !role_facets
                .iter()
                .all(|f| f.values.contains(&FacetValue::Role(c.role)) != f.negated)
        {
            continue;
        }
        let Some((ranges, score)) = plan.matcher.find(&c.text) else {
            continue;
        };
        let entry = sessions
            .entry(c.session_row)
            .or_insert_with(|| SessionResult {
                session: c.summary.clone(),
                relevance: 0.0,
                hits: vec![],
            });
        entry.hits.push(HitResult {
            hit: Hit {
                session: c.summary.key.clone(),
                msg_idx: c.idx,
                ranges,
                score: bm25.unwrap_or(score),
            },
            role: c.role,
            ts: c.ts,
            model: c.model,
            text: c.text,
        });
    }
    Ok(rank(
        sessions.into_values().collect(),
        query,
        plan.best_hit,
        now,
    ))
}

fn session_matches(facet: &Facet, s: &SessionSummary, now: DateTime<Utc>) -> bool {
    let contains =
        |field: Option<String>, v: &str| field.is_some_and(|f| f.to_lowercase().contains(v));
    facet.values.iter().any(|value| match (facet.key, value) {
        (FacetKey::Harness, FacetValue::Harness(h)) => s.key.harness == *h,
        (FacetKey::After, FacetValue::Time(w)) => s.updated >= w.resolve(now),
        (FacetKey::Before, FacetValue::Time(w)) => s.started < w.resolve(now),
        (FacetKey::Project, FacetValue::Text(v)) => contains(
            s.project.as_ref().map(|p| p.to_string_lossy().into_owned()),
            v,
        ),
        (FacetKey::Branch, FacetValue::Text(v)) => contains(s.branch.clone(), v),
        (FacetKey::Model, FacetValue::Text(v)) => s
            .models
            .iter()
            .any(|m| m.to_lowercase().contains(v.as_str())),
        _ => false,
    })
}

/// Rows of every session holding one of `terms` in any message.
fn excluded_sessions(conn: &Connection, terms: &[String]) -> Result<HashSet<i64>> {
    let mut out = HashSet::new();
    for term in terms {
        let one = std::slice::from_ref(term);
        let mut keep = |session: i64, text: String| {
            if literal_ranges(&text, one).is_some() {
                out.insert(session);
            }
        };
        match fts_expr(std::iter::once(term.as_str())) {
            Some(expr) => {
                let mut stmt = conn.prepare(
                    "SELECT m.session, m.text FROM messages_fts
                     JOIN messages m ON m.id = messages_fts.rowid WHERE messages_fts MATCH ?1",
                )?;
                let rows = stmt.query_map([expr], |r| Ok((r.get(0)?, r.get(1)?)))?;
                for row in rows {
                    let (s, t) = row?;
                    keep(s, t);
                }
            }
            None => {
                let mut stmt = conn.prepare("SELECT session, text FROM messages")?;
                let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
                for row in rows {
                    let (s, t) = row?;
                    keep(s, t);
                }
            }
        }
    }
    Ok(out)
}

fn rank(
    mut sessions: Vec<SessionResult>,
    query: &Query,
    best_hit: bool,
    now: DateTime<Utc>,
) -> SearchResults {
    for s in &mut sessions {
        s.hits.sort_by_key(|h| h.hit.msg_idx);
        let score = if best_hit {
            s.hits.iter().map(|h| h.hit.score).fold(f32::MIN, f32::max)
        } else {
            s.hits.len() as f32
        };
        let age_days = (now - s.session.updated).num_seconds().max(0) as f32 / 86_400.0;
        s.relevance = score * (0.5 + 0.5 * (-age_days / 30.0).exp2());
    }
    let top = sessions
        .iter()
        .map(|s| s.relevance)
        .fold(f32::MIN, f32::max);
    for s in &mut sessions {
        s.relevance = if top > 0.0 { s.relevance / top } else { 1.0 };
    }
    sessions.sort_by(|a, b| {
        let (a_up, b_up) = (a.session.updated, b.session.updated);
        match query.sort {
            Sort::Relevance => b.relevance.total_cmp(&a.relevance).then(b_up.cmp(&a_up)),
            Sort::Newest => b_up.cmp(&a_up),
            Sort::Oldest => a_up.cmp(&b_up),
        }
    });
    if let Some(limit) = query.limit {
        sessions.truncate(limit);
    }

    let mut groups: Vec<ResultGroup> = vec![];
    for s in sessions {
        let (harness, label) = group_of(&s.session, query.grouping);
        let at = match groups.iter().position(|g| g.label == label) {
            Some(at) => at,
            None => {
                groups.push(ResultGroup {
                    harness,
                    label,
                    hit_count: 0,
                    sessions: vec![],
                });
                groups.len() - 1
            }
        };
        groups[at].hit_count += s.hits.len();
        groups[at].sessions.push(s);
    }
    groups.sort_by(|a, b| {
        b.hit_count
            .cmp(&a.hit_count)
            .then(a.harness.cmp(&b.harness))
            .then(a.label.cmp(&b.label))
    });
    SearchResults {
        hit_count: groups.iter().map(|g| g.hit_count).sum(),
        session_count: groups.iter().map(|g| g.sessions.len()).sum(),
        groups,
    }
}

fn group_of(s: &SessionSummary, grouping: Grouping) -> (Option<HarnessId>, String) {
    match grouping {
        Grouping::Harness => (Some(s.key.harness), s.key.harness.code().into()),
        Grouping::Project => (
            None,
            s.project
                .as_ref()
                .map_or("(no project)".into(), |p| p.display().to_string()),
        ),
        Grouping::Day => (
            None,
            s.updated
                .with_timezone(&Local)
                .format("%Y-%m-%d")
                .to_string(),
        ),
        Grouping::None => (None, "all".into()),
    }
}

/// Byte ranges of every term in `text`, ignoring case, sorted and merged; `None` unless every term
/// appears. Terms are lowercase.
pub(crate) fn literal_ranges(text: &str, terms: &[String]) -> Option<Vec<Range<usize>>> {
    // Lowercase char by char, remembering where each folded byte came from.
    let mut folded = String::with_capacity(text.len());
    let mut origin = Vec::with_capacity(text.len() + 1);
    for (at, ch) in text.char_indices() {
        for lower in ch.to_lowercase() {
            let before = folded.len();
            folded.push(lower);
            origin.extend(std::iter::repeat(at).take(folded.len() - before));
        }
    }
    origin.push(text.len());
    let end_of = |folded_end: usize| {
        // The end of the original char that produced the last folded byte.
        let start = origin[folded_end - 1];
        start + text[start..].chars().next().map_or(0, char::len_utf8)
    };

    let mut ranges = vec![];
    for term in terms {
        let before = ranges.len();
        ranges.extend(
            folded
                .match_indices(term.as_str())
                .map(|(at, m)| origin[at]..end_of(at + m.len())),
        );
        if ranges.len() == before {
            return None;
        }
    }
    Some(merge(ranges))
}

/// Sorted, with overlapping and touching ranges merged.
fn merge(mut ranges: Vec<Range<usize>>) -> Vec<Range<usize>> {
    ranges.sort_by_key(|r| (r.start, r.end));
    let mut merged: Vec<Range<usize>> = vec![];
    for r in ranges {
        match merged.last_mut() {
            Some(last) if r.start <= last.end => last.end = last.end.max(r.end),
            _ => merged.push(r),
        }
    }
    merged
}

/// A project folder recorded on visible sessions.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProjectInfo {
    pub path: PathBuf,
    pub sessions: usize,
    /// The harnesses with sessions there, in table order.
    pub harnesses: Vec<HarnessId>,
    /// The newest session's update time, branch and harness.
    pub last_seen: DateTime<Utc>,
    pub branch: Option<String>,
    pub last_harness: HarnessId,
}

/// Every distinct project of the visible sessions, by path.
pub(crate) fn projects(conn: &Connection) -> Result<Vec<ProjectInfo>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {SESSION_COLS} FROM sessions s WHERE s.visible = 1 AND s.project IS NOT NULL"
    ))?;
    let rows = stmt.query_map([], summary_from_row)?;
    let mut out: std::collections::BTreeMap<PathBuf, ProjectInfo> = Default::default();
    for row in rows {
        let s = row?;
        let Some(path) = s.project.clone() else {
            continue;
        };
        let p = out.entry(path.clone()).or_insert_with(|| ProjectInfo {
            path,
            sessions: 0,
            harnesses: vec![],
            last_seen: s.updated,
            branch: s.branch.clone(),
            last_harness: s.key.harness,
        });
        p.sessions += 1;
        if !p.harnesses.contains(&s.key.harness) {
            p.harnesses.push(s.key.harness);
            p.harnesses.sort();
        }
        if s.updated > p.last_seen {
            p.last_seen = s.updated;
            p.branch = s.branch.clone();
            p.last_harness = s.key.harness;
        }
    }
    Ok(out.into_values().collect())
}

/// Visible sessions with a message that touched `path`: a recorded file path ending with its
/// components (`client.rs`, `src/client.rs` or the absolute path). Newest first.
pub(crate) fn sessions_touching(conn: &Connection, path: &Path) -> Result<Vec<SessionSummary>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {SESSION_COLS}, m.files FROM messages m JOIN sessions s ON s.id = m.session
         WHERE s.visible = 1 AND m.files != '[]'"
    ))?;
    let rows = stmt.query_map([], |r| {
        let files: String = r.get(SESSION_COL_COUNT)?;
        Ok((r.get::<_, i64>(0)?, summary_from_row(r)?, files))
    })?;
    let mut seen = HashSet::new();
    let mut out = vec![];
    for row in rows {
        let (id, summary, files) = row?;
        let files: Vec<PathBuf> = serde_json::from_str(&files).unwrap_or_default();
        if files.iter().any(|f| f.ends_with(path)) && seen.insert(id) {
            out.push(summary);
        }
    }
    out.sort_by_key(|s| std::cmp::Reverse(s.updated));
    Ok(out)
}

struct Candidate {
    session_row: i64,
    idx: u32,
    role: Role,
    ts: Option<DateTime<Utc>>,
    model: Option<String>,
    text: String,
    summary: SessionSummary,
}

fn time(ms: i64) -> DateTime<Utc> {
    Utc.timestamp_millis_opt(ms).single().unwrap_or_default()
}

/// The session columns of [`SESSION_COLS`], at the start of the row.
fn summary_from_row(r: &Row) -> rusqlite::Result<SessionSummary> {
    let harness = HarnessId::from_code(&r.get::<_, String>(1)?).unwrap_or(HarnessId::Cla);
    let key = |id: Option<String>| id.map(|id| SessionKey { harness, id });
    Ok(SessionSummary {
        key: SessionKey {
            harness,
            id: r.get(2)?,
        },
        synthetic_id: r.get(3)?,
        store: r.get(4)?,
        source_path: PathBuf::from(r.get::<_, String>(5)?),
        project: r.get::<_, Option<String>>(6)?.map(PathBuf::from),
        title: r.get(7)?,
        branch: r.get(8)?,
        models: serde_json::from_str(&r.get::<_, String>(9)?).unwrap_or_default(),
        started: time(r.get(10)?),
        updated: time(r.get(11)?),
        kind: if r.get::<_, String>(12)? == "subagent" {
            SessionKind::Subagent
        } else {
            SessionKind::Main
        },
        parent: key(r.get(13)?),
        resume_off: r.get(14)?,
    })
}

impl Candidate {
    /// [`SESSION_COLS`], then `m.idx, m.role, m.ts, m.model, m.text`.
    fn from_row(r: &Row) -> rusqlite::Result<Self> {
        let at = SESSION_COL_COUNT;
        Ok(Candidate {
            session_row: r.get(0)?,
            idx: r.get(at)?,
            role: Role::from_name(&r.get::<_, String>(at + 1)?).unwrap_or(Role::Tool),
            ts: r.get::<_, Option<i64>>(at + 2)?.map(time),
            model: r.get(at + 3)?,
            text: r.get(at + 4)?,
            summary: summary_from_row(r)?,
        })
    }
}
