//! Queries over the index: candidates from FTS5 (or a scan), facets, hit ranges and relevance.
//!
//! Hit ranges are computed here, in Rust, for the current match mode, by one [`Matcher`]: the
//! results, the reader and `--json` all get their ranges from it.

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Local, TimeZone, Utc};
use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Utf32Str};
use regex::{Regex, RegexBuilder};
use regex_syntax::hir::{Hir, HirKind};
use rusqlite::{Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use unicode_segmentation::UnicodeSegmentation;

use crate::config::{After, Case};
use crate::model::{HarnessId, Hit, Role, SessionKey, SessionKind};
use crate::parse::{parse, unquote, Facet, FacetKey, FacetValue, MatchMode, Parsed, When};
use crate::{Error, Result};

/// How sessions are ordered inside a group.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sort {
    #[default]
    Relevance,
    Newest,
    Oldest,
}

impl Sort {
    /// Every order, in the order `o` and Settings step through them.
    pub const ALL: &'static [Sort] = &[Sort::Relevance, Sort::Newest, Sort::Oldest];

    pub fn name(self) -> &'static str {
        match self {
            Sort::Relevance => "relevance",
            Sort::Newest => "newest",
            Sort::Oldest => "oldest",
        }
    }
}

/// How sessions are grouped. Groups are ordered by hit count.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Grouping {
    #[default]
    Harness,
    Project,
    /// By the local day a session was last updated.
    Day,
    None,
}

impl Grouping {
    /// Every grouping, in the order `g` and Settings step through them.
    pub const ALL: &'static [Grouping] = &[
        Grouping::Harness,
        Grouping::Project,
        Grouping::Day,
        Grouping::None,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Grouping::Harness => "harness",
            Grouping::Project => "project",
            Grouping::Day => "day",
            Grouping::None => "none",
        }
    }
}

/// What the user searches for, and how the results are shaped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Query {
    pub text: String,
    pub mode: MatchMode,
    /// Smart (the default) ignores case unless the free text has a capital letter.
    pub case: Case,
    pub sort: Sort,
    pub grouping: Grouping,
    /// Keep only the first sessions, in sort order.
    pub limit: Option<usize>,
    /// How many hits come back with their text, at most [`HITS_PER_SESSION`] per session, in
    /// rank order; `None` returns every hit. This is what keeps a search under its 50 ms budget
    /// when a common word hits most messages. Counts still cover every hit, except in
    /// [`Search::partial`] results.
    pub max_hits: Option<usize>,
    /// The default date range (`[search] after`): an `after:` facet added when the text has no
    /// `after:` or `before:` of its own. The text is left as typed.
    pub default_after: After,
    /// Include sessions a harness started on its own (`[index] subagents`). Off, they stay
    /// indexed and are only left out of the results.
    pub subagents: bool,
}

impl Query {
    pub fn new(text: impl Into<String>, mode: MatchMode) -> Self {
        Query {
            text: text.into(),
            mode,
            case: Case::default(),
            sort: Sort::default(),
            grouping: Grouping::default(),
            limit: None,
            max_hits: Some(Query::MAX_HITS),
            default_after: After::Any,
            subagents: true,
        }
    }

    /// The default [`Query::max_hits`].
    pub const MAX_HITS: usize = 500;

    /// Literal mode: every term must appear in one message, in any order.
    pub fn literal(text: impl Into<String>) -> Self {
        Query::new(text, MatchMode::Literal)
    }

    /// The query as the user's `config.toml` asks for it: case, default date range and
    /// subagent sessions.
    pub fn with_settings(self, config: &crate::config::Config) -> Self {
        self.with_case(config.search.case)
            .with_default_after(config.search.after)
            .with_subagents(config.index.subagents)
    }

    pub fn with_case(mut self, case: Case) -> Self {
        self.case = case;
        self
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

    pub fn with_max_hits(mut self, max_hits: Option<usize>) -> Self {
        self.max_hits = max_hits;
        self
    }

    pub fn with_default_after(mut self, after: After) -> Self {
        self.default_after = after;
        self
    }

    pub fn with_subagents(mut self, subagents: bool) -> Self {
        self.subagents = subagents;
        self
    }

    /// Whether the default range applies: it is set and the text has no `after:` or `before:`
    /// (negated or not) of its own.
    pub fn uses_default_after(&self) -> bool {
        self.default_after.days().is_some() && !has_range(&parse(&self.text, self.mode))
    }

    /// The parsed text, with the default range's `after:` added when it applies.
    fn parsed(&self) -> Parsed {
        let mut parsed = parse(&self.text, self.mode);
        match self.default_after.days() {
            Some(days) if !has_range(&parsed) => parsed.facets.push(Facet {
                negated: false,
                key: FacetKey::After,
                values: vec![FacetValue::Time(When::Ago(chrono::Duration::days(days)))],
            }),
            _ => {}
        }
        parsed
    }
}

/// Whether the text has an `after:` or `before:` facet of its own.
fn has_range(parsed: &Parsed) -> bool {
    parsed
        .facets
        .iter()
        .any(|f| matches!(f.key, FacetKey::After | FacetKey::Before))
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
    /// Its harness no longer keeps it: readable, but neither resumed nor revealed.
    pub removed: bool,
}

impl SessionSummary {
    /// Its harness's name (`Claude Code`).
    pub fn harness_name(&self) -> &'static str {
        self.key.harness.name()
    }
}

/// A hit together with the message it points at.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HitMessage {
    pub hit: Hit,
    pub role: Role,
    pub ts: Option<DateTime<Utc>>,
    pub model: Option<String>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SessionHits {
    pub session: SessionSummary,
    /// Normalised against the best session in the results: the best is `1.0`.
    pub relevance: f32,
    /// Every hit the session has (when the results aren't `partial`).
    pub hit_count: usize,
    /// In message order. A capped query (see [`Query::max_hits`]) keeps only the first few, and
    /// none past its budget, so this can be shorter than `hit_count`, even empty.
    pub hits: Vec<HitMessage>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SessionGroup {
    /// Set when grouping by harness.
    pub harness: Option<HarnessId>,
    /// The harness code, the project path (or `(no project)`), the day, or `all`.
    pub label: String,
    pub hit_count: usize,
    /// In the query's sort order.
    pub sessions: Vec<SessionHits>,
}

/// Groups ordered by hit count.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Search {
    pub groups: Vec<SessionGroup>,
    pub hit_count: usize,
    pub session_count: usize,
    /// A capped query that has to read message text (short terms, regex, fuzzy) stopped once it
    /// had enough hits, reading the newest sessions first: older sessions may be missing, and the
    /// counts are lower bounds.
    pub partial: bool,
}

/// Terms shorter than this can't use the trigram index, so they are matched by a scan.
const TRIGRAM: usize = 3;

/// A literal term or phrase: lowercased, unless it is matched case-sensitively.
#[derive(Clone)]
pub(crate) struct Term {
    text: String,
    case_sensitive: bool,
}

impl Term {
    /// Smart case decides per term, as nucleo does per fuzzy atom.
    fn new(raw: &str, case: Case) -> Term {
        let case_sensitive =
            fixed_case(case).unwrap_or_else(|| raw.chars().any(char::is_uppercase));
        let text = if case_sensitive {
            raw.to_owned()
        } else {
            raw.to_lowercase()
        };
        Term {
            text,
            case_sensitive,
        }
    }
}

/// The case rule every match mode shares: `Some(case-sensitive)` when the setting fixes it
/// (exact, ignore), `None` for smart case, where a capital letter decides: per term in literal
/// mode, over the pattern's literals in regex mode, per atom in fuzzy mode (nucleo's own).
fn fixed_case(case: Case) -> Option<bool> {
    match case {
        Case::Smart => None,
        Case::Ignore => Some(false),
        Case::Exact => Some(true),
    }
}

/// Finds hit ranges in one message for the current match mode.
enum Matcher {
    /// Terms and phrases, all required.
    Literal(Vec<Term>),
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
    /// Literal mode: terms whose sessions are dropped.
    excludes: Vec<Term>,
    /// A session's score is its best hit's (bm25, nucleo) rather than its hit count.
    best_hit: bool,
    /// The FTS match alone decides a hit: every term goes to the (case-folding) trigram index,
    /// and none is matched case-sensitively.
    exact: bool,
}

fn plan(text: &str, parsed: &Parsed, mode: MatchMode, case: Case) -> Result<Option<Plan>> {
    match mode {
        MatchMode::Literal => {
            let (includes, excludes) = literal_terms(text, parsed, case);
            if includes.is_empty() {
                return Ok(None);
            }
            let fts = fts_expr(includes.iter().map(|t| t.text.as_str()));
            let exact = includes
                .iter()
                .all(|t| !t.case_sensitive && t.text.chars().count() >= TRIGRAM);
            Ok(Some(Plan {
                exact,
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
            let sensitive = fixed_case(case).unwrap_or_else(|| has_capital(&pattern));
            let re = RegexBuilder::new(&pattern)
                .case_insensitive(!sensitive)
                .build()
                .map_err(|e| Error::InvalidRegex(e.to_string()))?;
            let literals = required_literals(&pattern);
            Ok(Some(Plan {
                matcher: Matcher::Regex(re),
                fts: fts_expr(literals.iter().map(String::as_str)),
                excludes: vec![],
                best_hit: false,
                exact: false,
            }))
        }
        MatchMode::Fuzzy => {
            let atoms: Vec<&str> = parsed.free_text().map(|s| &text[s]).collect();
            if atoms.is_empty() {
                return Ok(None);
            }
            let case = match fixed_case(case) {
                None => CaseMatching::Smart,
                Some(false) => CaseMatching::Ignore,
                Some(true) => CaseMatching::Respect,
            };
            let pattern = Pattern::parse(&atoms.join(" "), case, Normalization::Smart);
            Ok(Some(Plan {
                matcher: Matcher::Fuzzy(
                    Box::new(pattern),
                    Box::new(nucleo_matcher::Matcher::new(Config::DEFAULT)),
                ),
                fts: None,
                excludes: vec![],
                best_hit: true,
                exact: false,
            }))
        }
        // Matched by meaning, not by a matcher: see `search_semantic`.
        MatchMode::Semantic => Ok(None),
    }
}

/// Literal mode's terms: (required, excluded by `-term`).
fn literal_terms(text: &str, parsed: &Parsed, case: Case) -> (Vec<Term>, Vec<Term>) {
    let mut includes = vec![];
    let mut excludes = vec![];
    for span in parsed.free_text() {
        let token = &text[span];
        let (list, term) = match token.strip_prefix('-') {
            Some(rest) if !rest.is_empty() => (&mut excludes, rest),
            _ => (&mut includes, token),
        };
        let term = unquote(term);
        if !term.is_empty() {
            list.push(Term::new(term, case));
        }
    }
    (includes, excludes)
}

/// The `-term` exclusions of a query (literal mode only).
fn literal_excludes(text: &str, parsed: &Parsed, mode: MatchMode, case: Case) -> Vec<Term> {
    match mode {
        MatchMode::Literal => literal_terms(text, parsed, case).1,
        _ => vec![],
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

/// Smart case for a regex: whether a literal in `pattern` has a capital letter. Escapes and
/// classes (`\W`, `[A-Z]`) don't count.
fn has_capital(pattern: &str) -> bool {
    fn walk(hir: &Hir) -> bool {
        match hir.kind() {
            HirKind::Literal(lit) => String::from_utf8_lossy(&lit.0)
                .chars()
                .any(char::is_uppercase),
            HirKind::Concat(items) | HirKind::Alternation(items) => items.iter().any(walk),
            HirKind::Capture(cap) => walk(&cap.sub),
            HirKind::Repetition(rep) => walk(&rep.sub),
            _ => false,
        }
    }
    match regex_syntax::parse(pattern) {
        Ok(hir) => walk(&hir),
        Err(_) => pattern.chars().any(char::is_uppercase),
    }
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
    s.project, s.title, s.branch, s.models, s.started, s.updated, s.kind, s.parent, s.resume_off,
    s.removed";
const SESSION_COL_COUNT: usize = 16;

/// Hits a capped query keeps per session (in message order).
pub const HITS_PER_SESSION: usize = 20;

/// Message text a capped query reads at most to decide its hits (short terms, regex, fuzzy),
/// newest sessions first, before it settles for `partial` results.
const SCAN_BYTES: usize = 8 << 20;

pub(crate) fn search(conn: &Connection, query: &Query, now: DateTime<Utc>) -> Result<Search> {
    let parsed = query.parsed();
    let plan = plan(&query.text, &parsed, query.mode, query.case)?;
    let spans = Spans::visible(conn)?;
    let excludes = match &plan {
        Some(plan) => plan.excludes.clone(),
        None => literal_excludes(&query.text, &parsed, query.mode, query.case),
    };
    let admission = Admission::new(conn, &spans, &parsed, &excludes, query, now)?;
    let mut sessions = Sessions::default();
    let Some(mut plan) = plan else {
        return browse(conn, &spans, &admission, &mut sessions, query, now);
    };
    let found = if plan.exact {
        let expr = plan
            .fts
            .clone()
            .expect("an exact plan has an FTS expression");
        find_exact(conn, &spans, &admission, &mut sessions, &expr)?
    } else {
        find_verified(
            conn,
            &spans,
            &admission,
            &mut sessions,
            &mut plan,
            query.max_hits,
        )?
    };
    // Without bm25 scores (too many hits to score), sessions rank by hit count.
    let best_hit = plan.best_hit && found.scored;
    finish(
        conn,
        found,
        sessions,
        best_hit,
        Some(&mut plan.matcher),
        query,
        now,
    )
}

/// The free text a semantic query is matched by: its words and phrases, without facets and
/// `-term`s, joined by spaces; `None` when there is none.
pub(crate) fn semantic_text(query: &Query) -> Option<String> {
    let parsed = parse(&query.text, query.mode);
    let words: Vec<&str> = parsed
        .free_text()
        .map(|span| &query.text[span])
        .filter(|t| !(t.starts_with('-') && t.len() > 1))
        .map(unquote)
        .filter(|t| !t.is_empty())
        .collect();
    (!words.is_empty()).then(|| words.join(" "))
}

/// Similarity hits a semantic query keeps at most.
pub const SEMANTIC_HITS: usize = 200;

/// A semantic-mode query. A Hit is a message whose similarity to `vector` (the embedded
/// [`semantic_text`], compared with the vectors of `model`) is above `tuning.threshold`, at most
/// [`SEMANTIC_HITS`] of them by similarity, or a message matching the free text as a literal
/// Query would. Hits are scored by reciprocal-rank fusion of their similarity and bm25 ranks
/// (`tuning.k`, [`crate::semantic::RRF_K`] by default). Facets and `-term`s apply as in literal mode; without free text (`vector` is
/// `None`) sessions are listed by recency.
pub(crate) fn search_semantic(
    conn: &Connection,
    query: &Query,
    vector: Option<&[f32]>,
    model: &str,
    tuning: crate::semantic::Tuning,
    now: DateTime<Utc>,
) -> Result<Search> {
    let crate::semantic::Tuning { threshold, k } = tuning;
    let parsed = query.parsed();
    let spans = Spans::visible(conn)?;
    let mut literal = plan(&query.text, &parsed, MatchMode::Literal, query.case)?;
    let excludes = literal_terms(&query.text, &parsed, query.case).1;
    let admission = Admission::new(conn, &spans, &parsed, &excludes, query, now)?;
    let mut sessions = Sessions::default();
    let Some(vector) = vector else {
        return browse(conn, &spans, &admission, &mut sessions, query, now);
    };
    // Per message: its session, and its best chunk's similarity and byte range.
    let mut best: HashMap<i64, (i64, f32, Range<usize>)> = HashMap::new();
    let mut admitted: HashMap<i64, bool> = HashMap::new();
    let mut stmt = conn.prepare_cached(
        "SELECT v.message, v.scale, v.vec, m.role, v.start, v.end FROM vectors v
         JOIN messages m ON m.id = v.message WHERE v.model = ?1",
    )?;
    let mut rows = stmt.query([model])?;
    while let Some(r) = rows.next()? {
        let id: i64 = r.get(0)?;
        let Some(session) = spans.session_of(id) else {
            continue;
        };
        let role = Role::from_name(&r.get::<_, String>(3)?).unwrap_or(Role::Tool);
        if !admission.role(role) {
            continue;
        }
        let ok = match admitted.get(&session) {
            Some(ok) => *ok,
            None => {
                let ok = admission.session(conn, &mut sessions, session)?;
                admitted.insert(session, ok);
                ok
            }
        };
        if !ok {
            continue;
        }
        let blob = r.get_ref(2)?.as_blob().map_err(rusqlite::Error::from)?;
        let sim = crate::semantic::similarity(vector, r.get(1)?, blob);
        if best.get(&id).is_none_or(|(_, s, _)| sim > *s) {
            let range = r.get::<_, i64>(4)? as usize..r.get::<_, i64>(5)? as usize;
            best.insert(id, (session, sim, range));
        }
    }

    // Hits by meaning, best first.
    let mut by_meaning: Vec<(i64, f32)> = best
        .iter()
        .filter(|(_, (_, sim, _))| threshold.is_none_or(|t| *sim > t))
        .map(|(id, (_, sim, _))| (*id, *sim))
        .collect();
    by_meaning.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    by_meaning.truncate(SEMANTIC_HITS);

    // Hits by words, as literal mode finds them.
    let mut partial = false;
    let mut by_words: Vec<(i64, Found)> = vec![];
    let mut bm25 = vec![];
    if let Some(plan) = literal.as_mut() {
        let finds = if plan.exact {
            let expr = plan
                .fts
                .clone()
                .expect("an exact plan has an FTS expression");
            find_exact(conn, &spans, &admission, &mut sessions, &expr)?
        } else {
            find_verified(
                conn,
                &spans,
                &admission,
                &mut sessions,
                plan,
                query.max_hits,
            )?
        };
        partial = finds.partial;
        let scored = plan.best_hit && finds.scored;
        for (session, hits) in finds.sessions {
            for hit in hits {
                // Unscored matches tie.
                bm25.push((hit.id, if scored { hit.score } else { 0.0 }));
                by_words.push((session, hit));
            }
        }
    }
    bm25.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));

    let mut fused: HashMap<i64, (i64, Found)> = HashMap::new();
    for (session, mut hit) in by_words {
        hit.chunk = None;
        fused.insert(hit.id, (session, hit));
    }
    for (rank, (id, _)) in by_meaning.iter().enumerate() {
        let session = best[id].0;
        let (_, hit) = fused.entry(*id).or_insert_with(|| {
            (
                session,
                Found {
                    id: *id,
                    score: 0.0,
                    matched: None,
                    chunk: None,
                    similarity: None,
                    by_meaning: false,
                },
            )
        });
        hit.by_meaning = true;
        hit.score = 1.0 / (k + rank as f32 + 1.0);
    }
    for (id, rank) in fractional_ranks(&bm25) {
        if let Some((_, hit)) = fused.get_mut(&id) {
            if !hit.by_meaning {
                hit.score = 0.0;
            }
            hit.score += 1.0 / (k + rank);
        }
    }
    let mut found: HashMap<i64, Vec<Found>> = HashMap::new();
    for (id, (session, mut hit)) in fused {
        if let Some((_, sim, range)) = best.get(&id) {
            hit.similarity = Some(sim.clamp(0.0, 1.0));
            hit.chunk = Some(range.clone());
        }
        found.entry(session).or_default().push(hit);
    }
    for hits in found.values_mut() {
        hits.sort_by_key(|f| f.id);
    }
    let mut matcher = literal.map(|plan| plan.matcher);
    let found = Finds {
        sessions: found,
        partial,
        scored: true,
    };
    finish(conn, found, sessions, true, matcher.as_mut(), query, now)
}

/// 1-based ranks of `(id, score)` sorted best first, tied scores sharing their average rank.
fn fractional_ranks(sorted: &[(i64, f32)]) -> Vec<(i64, f32)> {
    let mut out = Vec::with_capacity(sorted.len());
    let mut at = 0;
    while at < sorted.len() {
        let tied = sorted[at..]
            .iter()
            .take_while(|(_, s)| *s == sorted[at].1)
            .count();
        let rank = at as f32 + (tied as f32 + 1.0) / 2.0;
        out.extend(sorted[at..at + tied].iter().map(|(id, _)| (*id, rank)));
        at += tied;
    }
    out
}

/// Ranks what a finder found and reads the text of the hits kept: every hit uncapped, else up
/// to the budget in rank order. `matcher` finds each hit's ranges; without one they are empty.
fn finish(
    conn: &Connection,
    found: Finds,
    mut sessions: Sessions,
    best_hit: bool,
    mut matcher: Option<&mut Matcher>,
    query: &Query,
    now: DateTime<Utc>,
) -> Result<Search> {
    let Finds {
        sessions: found,
        partial,
        ..
    } = found;
    let mut ranked: Vec<(SessionHits, Vec<Found>)> = Vec::with_capacity(found.len());
    for (row, hits) in found {
        let summary = sessions.0.remove(&row).flatten().expect("admitted");
        ranked.push((
            SessionHits {
                session: summary,
                relevance: session_score(&hits, best_hit),
                hit_count: hits.len(),
                hits: vec![],
            },
            hits,
        ));
    }
    rank(&mut ranked, query, now);

    let mut budget = query.max_hits.unwrap_or(usize::MAX);
    let per_session = if query.max_hits.is_some() {
        HITS_PER_SESSION
    } else {
        usize::MAX
    };
    let mut read =
        conn.prepare_cached("SELECT idx, role, ts, model, text FROM messages WHERE id = ?1")?;
    for (result, hits) in &mut ranked {
        let keep = hits.len().min(per_session).min(budget);
        budget -= keep;
        for f in hits.drain(..).take(keep) {
            let msg = match (f.matched, matcher.as_deref_mut()) {
                (Some(msg), _) => msg,
                (None, Some(matcher)) => {
                    let msg = read.query_row([f.id], Msg::from_row)?;
                    match matcher.find(&msg.text) {
                        Some((ranges, _)) => Msg { ranges, ..msg },
                        None if f.by_meaning => msg,
                        // The trigram index folds case a little differently from Rust.
                        None => continue,
                    }
                }
                (None, None) => read.query_row([f.id], Msg::from_row)?,
            };
            // A Hit by meaning alone shows its best chunk; literal ranges point into the whole
            // text (the reader highlights them there), so a Hit that has some keeps it whole.
            let cut = match &f.chunk {
                Some(chunk) if msg.ranges.is_empty() => msg.text.get(chunk.clone()),
                _ => None,
            };
            let msg = match cut {
                Some(cut) if cut.len() < msg.text.len() => Msg {
                    text: cut.to_owned(),
                    ..msg
                },
                _ => msg,
            };
            result.hits.push(HitMessage {
                hit: Hit {
                    session: result.session.key.clone(),
                    msg_idx: msg.idx,
                    ranges: msg.ranges,
                    score: f.score,
                    best_chunk: f.chunk,
                    similarity: f.similarity,
                },
                role: msg.role,
                ts: msg.ts,
                model: msg.model,
                text: msg.text,
            });
        }
    }
    let mut results = group(ranked.into_iter().map(|(r, _)| r).collect(), query.grouping);
    results.partial = partial;
    Ok(results)
}

/// Every hit `query` has in one visible session, in message order, uncapped: what a session past
/// the hit budget (see [`Query::max_hits`]) shows once it is opened. Session facets are not
/// checked (the session was listed); `role:` is. Empty without positive terms.
pub(crate) fn session_hits(
    conn: &Connection,
    key: &SessionKey,
    query: &Query,
) -> Result<Vec<HitMessage>> {
    let parsed = parse(&query.text, query.mode);
    let Some(mut plan) = plan(&query.text, &parsed, query.mode, query.case)? else {
        return Ok(vec![]);
    };
    let Some((first, last)) = message_span(conn, key)? else {
        return Ok(vec![]);
    };
    let roles = role_facets(&parsed);
    let mut stmt = conn.prepare_cached(
        "SELECT idx, role, ts, model, text FROM messages WHERE id BETWEEN ?1 AND ?2 ORDER BY id",
    )?;
    let mut rows = stmt.query([first, last])?;
    let mut out = vec![];
    while let Some(r) = rows.next()? {
        let msg = Msg::from_row(r)?;
        if !role_admits(&roles, msg.role) {
            continue;
        }
        if let Some((ranges, score)) = plan.matcher.find(&msg.text) {
            out.push(HitMessage {
                hit: Hit {
                    session: key.clone(),
                    msg_idx: msg.idx,
                    ranges,
                    score,
                    best_chunk: None,
                    similarity: None,
                },
                role: msg.role,
                ts: msg.ts,
                model: msg.model,
                text: msg.text,
            });
        }
    }
    Ok(out)
}

/// The first and last message ids of the visible session `key`; `None` when it isn't indexed.
fn message_span(conn: &Connection, key: &SessionKey) -> Result<Option<(i64, i64)>> {
    Ok(conn
        .prepare_cached(
            "SELECT msg_first, msg_last FROM sessions WHERE harness = ?1 AND sid = ?2 AND visible = 1",
        )?
        .query_row(rusqlite::params![key.harness.code(), key.id], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))
        })
        .optional()?)
}

/// The query's `role:` facets.
fn role_facets(parsed: &Parsed) -> Vec<&Facet> {
    parsed
        .facets
        .iter()
        .filter(|f| f.key == FacetKey::Role)
        .collect()
}

/// Whether every `role:` facet admits `role`.
fn role_admits(roles: &[&Facet], role: Role) -> bool {
    roles
        .iter()
        .all(|f| f.values.contains(&FacetValue::Role(role)) != f.negated)
}

/// [`session_hits`] for a semantic query: every message of the session that is a Hit by meaning
/// (similarity to `vector` above `threshold`, with the vectors of `model`) or matches the free
/// text as a literal Query would, in message order, as [`search_semantic`] shows them. Not capped
/// at [`SEMANTIC_HITS`]: that cap ranks messages across sessions. Empty without free text.
pub(crate) fn session_hits_semantic(
    conn: &Connection,
    key: &SessionKey,
    query: &Query,
    vector: Option<&[f32]>,
    model: &str,
    threshold: Option<f32>,
) -> Result<Vec<HitMessage>> {
    let Some(vector) = vector else {
        return Ok(vec![]);
    };
    let parsed = query.parsed();
    let mut literal = plan(&query.text, &parsed, MatchMode::Literal, query.case)?;
    let Some((first, last)) = message_span(conn, key)? else {
        return Ok(vec![]);
    };
    // Per message: its best chunk's similarity and byte range.
    let mut best: HashMap<i64, (f32, Range<usize>)> = HashMap::new();
    let mut stmt = conn.prepare_cached(
        "SELECT message, scale, vec, start, end FROM vectors
         WHERE model = ?1 AND message BETWEEN ?2 AND ?3",
    )?;
    let mut rows = stmt.query(rusqlite::params![model, first, last])?;
    while let Some(r) = rows.next()? {
        let id: i64 = r.get(0)?;
        let blob = r.get_ref(2)?.as_blob().map_err(rusqlite::Error::from)?;
        let sim = crate::semantic::similarity(vector, r.get(1)?, blob);
        if best.get(&id).is_none_or(|(s, _)| sim > *s) {
            let range = r.get::<_, i64>(3)? as usize..r.get::<_, i64>(4)? as usize;
            best.insert(id, (sim, range));
        }
    }
    let roles = role_facets(&parsed);
    let mut stmt = conn.prepare_cached(
        "SELECT idx, role, ts, model, text, id FROM messages WHERE id BETWEEN ?1 AND ?2 ORDER BY id",
    )?;
    let mut rows = stmt.query([first, last])?;
    let mut out = vec![];
    while let Some(r) = rows.next()? {
        let msg = Msg::from_row(r)?;
        let id: i64 = r.get(5)?;
        if !role_admits(&roles, msg.role) {
            continue;
        }
        let found = literal.as_mut().and_then(|p| p.matcher.find(&msg.text));
        let close = best.get(&id);
        let by_meaning = close.is_some_and(|(sim, _)| threshold.is_none_or(|t| *sim > t));
        let ranges = match found {
            Some((ranges, _)) => ranges,
            None if by_meaning => vec![],
            None => continue,
        };
        let chunk = close.map(|(_, range)| range.clone());
        // As in a search: a Hit by meaning alone shows its best chunk.
        let text = match &chunk {
            Some(chunk) if ranges.is_empty() => msg.text.get(chunk.clone()).map(str::to_owned),
            _ => None,
        };
        out.push(HitMessage {
            hit: Hit {
                session: key.clone(),
                msg_idx: msg.idx,
                ranges,
                score: close.map_or(0.0, |(sim, _)| *sim),
                best_chunk: chunk,
                similarity: close.map(|(sim, _)| sim.clamp(0.0, 1.0)),
            },
            role: msg.role,
            ts: msg.ts,
            model: msg.model,
            text: text.unwrap_or(msg.text),
        });
    }
    Ok(out)
}

/// A query without positive terms: every session its facets and exclusions admit, without hit
/// rows, ranked by recency alone.
fn browse(
    conn: &Connection,
    spans: &Spans,
    admission: &Admission,
    sessions: &mut Sessions,
    query: &Query,
    now: DateTime<Utc>,
) -> Result<Search> {
    let mut ranked: Vec<(SessionHits, ())> = vec![];
    for span in &spans.0 {
        if !admission.session(conn, sessions, span.row)? {
            continue;
        }
        let summary = sessions.0.remove(&span.row).flatten().expect("admitted");
        ranked.push((
            SessionHits {
                session: summary,
                relevance: 1.0,
                hit_count: 0,
                hits: vec![],
            },
            (),
        ));
    }
    rank(&mut ranked, query, now);
    Ok(group(
        ranked.into_iter().map(|(r, _)| r).collect(),
        query.grouping,
    ))
}

/// What admits a matching message, besides the match itself.
struct Admission<'a> {
    session: Vec<&'a Facet>,
    role: Vec<&'a Facet>,
    /// Session rows dropped by a `-term`.
    excluded: HashSet<i64>,
    /// Subagent sessions are admitted.
    subagents: bool,
    now: DateTime<Utc>,
}

impl<'a> Admission<'a> {
    /// The query's facets, its `-term` exclusions and its subagent setting.
    fn new(
        conn: &Connection,
        spans: &Spans,
        parsed: &'a Parsed,
        excludes: &[Term],
        query: &Query,
        now: DateTime<Utc>,
    ) -> Result<Self> {
        Ok(Admission {
            session: parsed
                .facets
                .iter()
                .filter(|f| f.key != FacetKey::Role)
                .collect(),
            role: parsed
                .facets
                .iter()
                .filter(|f| f.key == FacetKey::Role)
                .collect(),
            excluded: excluded_sessions(conn, spans, excludes)?,
            subagents: query.subagents,
            now,
        })
    }

    fn role(&self, role: Role) -> bool {
        self.role
            .iter()
            .all(|f| f.values.contains(&FacetValue::Role(role)) != f.negated)
    }

    fn session(&self, conn: &Connection, sessions: &mut Sessions, row: i64) -> Result<bool> {
        if self.excluded.contains(&row) {
            return Ok(false);
        }
        Ok(match sessions.get(conn, row)? {
            Some(summary) => {
                (self.subagents || summary.kind != SessionKind::Subagent)
                    && self
                        .session
                        .iter()
                        .all(|f| session_matches(f, summary, self.now) != f.negated)
            }
            None => false,
        })
    }
}

/// What a finder found: hits by session row.
struct Finds {
    sessions: HashMap<i64, Vec<Found>>,
    /// The scan stopped early (see [`Search::partial`]).
    partial: bool,
    /// Hits carry their bm25 score.
    scored: bool,
}

/// Up to this many admitted FTS matches (after facets) get a bm25 score. Scoring costs as much
/// again as matching: past it a search can't keep its 50 ms budget (`the` over the 5k-session
/// perf corpus: 20 ms unscored, 52–62 ms scored), and a term in that many messages weighs next to
/// nothing in bm25 anyway (its IDF is near zero), so sessions rank by hit count instead.
const BM25_ROWS: usize = 10_000;

/// Up to this many admitted sessions are scored one message span at a time (FTS5 seeks to each
/// rowid range), rather than by scoring the whole match.
const SPAN_SCORING: usize = 64;

/// The rows matching `expr`, in rowid order, with their role when `roles` (one join more).
fn fts_rows(conn: &Connection, expr: &str, roles: bool) -> Result<Vec<(i64, Option<Role>)>> {
    let sql = if roles {
        "SELECT f.rowid, m.role FROM messages_fts f
         JOIN messages m ON m.id = f.rowid WHERE messages_fts MATCH ?1"
    } else {
        "SELECT rowid, NULL FROM messages_fts WHERE messages_fts MATCH ?1"
    };
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map([expr], |r| {
        let role: Option<String> = r.get(1)?;
        Ok((
            r.get(0)?,
            role.map(|role| Role::from_name(&role).unwrap_or(Role::Tool)),
        ))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// bm25 scores (higher is better) of the admitted rows matching `expr`, or `None` when they are
/// more than [`BM25_ROWS`]. `admitted` are the message spans of the sessions the facets let
/// through, holding `rows` of the `matched` rows.
fn fts_scores(
    conn: &Connection,
    expr: &str,
    admitted: &[(i64, i64)],
    rows: usize,
    matched: usize,
) -> Result<Option<HashMap<i64, f32>>> {
    if rows > BM25_ROWS {
        return Ok(None);
    }
    let mut out = HashMap::with_capacity(rows);
    if rows < matched && admitted.len() <= SPAN_SCORING {
        let mut stmt = conn.prepare_cached(
            "SELECT rowid, -bm25(messages_fts) FROM messages_fts
             WHERE messages_fts MATCH ?1 AND rowid BETWEEN ?2 AND ?3",
        )?;
        for &(first, last) in admitted {
            let scores = stmt.query_map(rusqlite::params![expr, first, last], |r| {
                Ok((r.get(0)?, r.get::<_, f64>(1)? as f32))
            })?;
            for score in scores {
                let (id, score) = score?;
                out.insert(id, score);
            }
        }
        return Ok(Some(out));
    }
    let mut stmt = conn.prepare(
        "SELECT rowid, -bm25(messages_fts) FROM messages_fts WHERE messages_fts MATCH ?1",
    )?;
    let scores = stmt.query_map([expr], |r| Ok((r.get(0)?, r.get::<_, f64>(1)? as f32)))?;
    for score in scores {
        let (id, score) = score?;
        out.insert(id, score);
    }
    Ok(Some(out))
}

/// Every hit, when the FTS match decides it alone: row ids and scores only, no text.
fn find_exact(
    conn: &Connection,
    spans: &Spans,
    admission: &Admission,
    sessions: &mut Sessions,
    expr: &str,
) -> Result<Finds> {
    let mut found: HashMap<i64, Vec<Found>> = HashMap::new();
    let mut admitted: HashMap<i64, bool> = HashMap::new();
    let mut admitted_spans = vec![];
    let rows = fts_rows(conn, expr, !admission.role.is_empty())?;
    let matched = rows.len();
    for (id, role) in rows {
        let Some(at) = spans.index_of(id) else {
            continue;
        };
        let session = spans.0[at].row;
        if role.is_some_and(|role| !admission.role(role)) {
            continue;
        }
        let ok = match admitted.get(&session) {
            Some(ok) => *ok,
            None => {
                let ok = admission.session(conn, sessions, session)?;
                admitted.insert(session, ok);
                if ok {
                    admitted_spans.push((spans.0[at].first, spans.0[at].last));
                }
                ok
            }
        };
        if ok {
            found.entry(session).or_default().push(Found {
                id,
                score: 1.0,
                matched: None,
                chunk: None,
                similarity: None,
                by_meaning: false,
            });
        }
    }
    let rows = found.values().map(Vec::len).sum();
    let scores = fts_scores(conn, expr, &admitted_spans, rows, matched)?;
    if let Some(scores) = &scores {
        for f in found.values_mut().flatten() {
            f.score = scores.get(&f.id).copied().unwrap_or(1.0);
        }
    }
    Ok(Finds {
        sessions: found,
        partial: false,
        scored: scores.is_some(),
    })
}

/// Hits whose text must be read to decide them: FTS candidates, or every message. A capped
/// query reads sessions newest first and stops once it has enough hits (`partial`).
fn find_verified(
    conn: &Connection,
    spans: &Spans,
    admission: &Admission,
    sessions: &mut Sessions,
    plan: &mut Plan,
    max_hits: Option<usize>,
) -> Result<Finds> {
    // Candidate message rows per session, `None` meaning all of them. A scan scores hits with
    // the matcher (nucleo in fuzzy mode).
    let mut scored = true;
    let mut candidates: Vec<(usize, Option<Candidates>)> = match &plan.fts {
        Some(expr) => {
            let rows = fts_rows(conn, expr, false)?;
            let matched = rows.len();
            let mut by_span: HashMap<usize, Vec<(i64, f32)>> = HashMap::new();
            for (id, _) in rows {
                if let Some(at) = spans.index_of(id) {
                    by_span.entry(at).or_default().push((id, 1.0));
                }
            }
            // Facets first, so the bm25 cutoff counts only what they admit.
            let mut admitted = vec![];
            let mut dropped = vec![];
            for (&at, ids) in &by_span {
                if admission.session(conn, sessions, spans.0[at].row)? {
                    admitted.push((at, ids.len()));
                } else {
                    dropped.push(at);
                }
            }
            for at in dropped {
                by_span.remove(&at);
            }
            let scores = if plan.best_hit {
                let rows = admitted.iter().map(|(_, n)| n).sum();
                let ranges: Vec<(i64, i64)> = admitted
                    .iter()
                    .map(|&(at, _)| (spans.0[at].first, spans.0[at].last))
                    .collect();
                fts_scores(conn, expr, &ranges, rows, matched)?
            } else {
                None
            };
            scored = scores.is_some();
            if let Some(scores) = &scores {
                for (id, score) in by_span.values_mut().flatten() {
                    *score = scores.get(id).copied().unwrap_or(1.0);
                }
            }
            by_span
                .into_iter()
                .map(|(at, ids)| (at, Some(ids)))
                .collect()
        }
        None => (0..spans.0.len()).map(|at| (at, None)).collect(),
    };
    candidates.sort_by_key(|(at, _)| std::cmp::Reverse((spans.0[*at].updated, spans.0[*at].row)));

    let mut one =
        conn.prepare_cached("SELECT idx, role, ts, model, text FROM messages WHERE id = ?1")?;
    let mut range = conn.prepare_cached(
        "SELECT idx, role, ts, model, text, id FROM messages WHERE id BETWEEN ?1 AND ?2 ORDER BY id",
    )?;
    let mut found: HashMap<i64, Vec<Found>> = HashMap::new();
    let mut kept = 0;
    let mut read = 0;
    let total = candidates.len();
    for (n, (at, ids)) in candidates.into_iter().enumerate() {
        if max_hits.is_some_and(|max| kept >= max || read >= SCAN_BYTES) {
            return Ok(Finds {
                sessions: found,
                partial: n < total,
                scored,
            });
        }
        let span = &spans.0[at];
        if !admission.session(conn, sessions, span.row)? {
            continue;
        }
        let mut hits = vec![];
        let mut check = |id: i64, msg: Msg, bm25: Option<f32>| {
            read += msg.text.len();
            if !admission.role(msg.role) {
                return;
            }
            if let Some((ranges, score)) = plan.matcher.find(&msg.text) {
                hits.push(Found {
                    id,
                    score: bm25.unwrap_or(score),
                    matched: Some(Msg { ranges, ..msg }),
                    chunk: None,
                    similarity: None,
                    by_meaning: false,
                });
            }
        };
        match ids {
            Some(mut ids) => {
                ids.sort_by_key(|(id, _)| *id);
                for (id, bm25) in ids {
                    check(id, one.query_row([id], Msg::from_row)?, Some(bm25));
                }
            }
            None => {
                let mut rows = range.query([span.first, span.last])?;
                while let Some(r) = rows.next()? {
                    check(r.get(5)?, Msg::from_row(r)?, None);
                }
            }
        }
        if !hits.is_empty() {
            kept += hits.len().min(HITS_PER_SESSION);
            found.insert(span.row, hits);
        }
    }
    Ok(Finds {
        sessions: found,
        partial: false,
        scored,
    })
}

/// A session's FTS candidates: message rows and their scores.
type Candidates = Vec<(i64, f32)>;

/// A matching message; its text is read now (verified) or only if it is kept.
struct Found {
    /// The message row.
    id: i64,
    score: f32,
    matched: Option<Msg>,
    /// The byte range of the best chunk (semantic mode).
    chunk: Option<Range<usize>>,
    /// The best chunk's similarity, clamped to 0–1 (semantic mode).
    similarity: Option<f32>,
    /// A Hit by meaning (semantic mode): kept without ranges when it doesn't match literally.
    by_meaning: bool,
}

/// A message as a hit shows it.
struct Msg {
    idx: u32,
    role: Role,
    ts: Option<DateTime<Utc>>,
    model: Option<String>,
    text: String,
    ranges: Vec<Range<usize>>,
}

impl Msg {
    /// `idx, role, ts, model, text` at the start of the row.
    fn from_row(r: &Row) -> rusqlite::Result<Self> {
        Ok(Msg {
            idx: r.get(0)?,
            role: Role::from_name(&r.get::<_, String>(1)?).unwrap_or(Role::Tool),
            ts: r.get::<_, Option<i64>>(2)?.map(time),
            model: r.get(3)?,
            text: r.get(4)?,
            ranges: vec![],
        })
    }
}

/// The message rows of each visible session, sorted, to map an FTS rowid to its session
/// without reading the messages table.
struct Spans(Vec<Span>);

struct Span {
    row: i64,
    first: i64,
    last: i64,
    updated: i64,
}

impl Spans {
    fn visible(conn: &Connection) -> Result<Self> {
        let mut stmt = conn.prepare_cached(
            "SELECT id, msg_first, msg_last, updated FROM sessions
             WHERE visible = 1 AND msg_last >= msg_first ORDER BY msg_first",
        )?;
        let spans = stmt
            .query_map([], |r| {
                Ok(Span {
                    row: r.get(0)?,
                    first: r.get(1)?,
                    last: r.get(2)?,
                    updated: r.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Spans(spans))
    }

    fn index_of(&self, message: i64) -> Option<usize> {
        let at = self
            .0
            .partition_point(|s| s.first <= message)
            .checked_sub(1)?;
        (message <= self.0[at].last).then_some(at)
    }

    /// The visible session holding `message`; `None` for a hidden copy's message.
    fn session_of(&self, message: i64) -> Option<i64> {
        self.index_of(message).map(|at| self.0[at].row)
    }
}

/// Session summaries by row, read once each; `None` for a hidden copy.
#[derive(Default)]
struct Sessions(HashMap<i64, Option<SessionSummary>>);

impl Sessions {
    fn get(&mut self, conn: &Connection, row: i64) -> Result<Option<&SessionSummary>> {
        let summary = match self.0.entry(row) {
            Entry::Occupied(e) => e.into_mut(),
            Entry::Vacant(e) => e.insert(
                conn.prepare_cached(&format!(
                    "SELECT {SESSION_COLS} FROM sessions s WHERE s.id = ?1 AND s.visible = 1"
                ))?
                .query_row([row], summary_from_row)
                .optional()?,
            ),
        };
        Ok(summary.as_ref())
    }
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
        (FacetKey::Removed, FacetValue::Flag(yes)) => s.removed == *yes,
        _ => false,
    })
}

/// Rows of every session holding one of `terms` in any message.
fn excluded_sessions(conn: &Connection, spans: &Spans, terms: &[Term]) -> Result<HashSet<i64>> {
    let mut out = HashSet::new();
    for term in terms {
        let one = std::slice::from_ref(term);
        match fts_expr(std::iter::once(term.text.as_str())) {
            // The trigram index matches a 3+ char term exactly: no text to read.
            Some(expr) if !term.case_sensitive => {
                let mut stmt =
                    conn.prepare("SELECT rowid FROM messages_fts WHERE messages_fts MATCH ?1")?;
                let rows = stmt.query_map([expr], |r| r.get::<_, i64>(0))?;
                for id in rows {
                    out.extend(spans.session_of(id?));
                }
            }
            // A case-sensitive term checks the index's case-folded candidates.
            Some(expr) => {
                let mut stmt = conn.prepare(
                    "SELECT session, text FROM messages WHERE id IN
                     (SELECT rowid FROM messages_fts WHERE messages_fts MATCH ?1)",
                )?;
                let mut rows = stmt.query([expr])?;
                while let Some(r) = rows.next()? {
                    if literal_ranges(&r.get::<_, String>(1)?, one).is_some() {
                        out.insert(r.get(0)?);
                    }
                }
            }
            None => {
                let mut stmt = conn.prepare("SELECT session, text FROM messages")?;
                let mut rows = stmt.query([])?;
                while let Some(r) = rows.next()? {
                    if literal_ranges(&r.get::<_, String>(1)?, one).is_some() {
                        out.insert(r.get(0)?);
                    }
                }
            }
        }
    }
    Ok(out)
}

/// A session's raw score: its best hit's (bm25, nucleo) or its hit count.
fn session_score(hits: &[Found], best_hit: bool) -> f32 {
    if best_hit {
        hits.iter().map(|h| h.score).fold(f32::MIN, f32::max)
    } else {
        hits.len() as f32
    }
}

/// Weighs each session's raw score (in `relevance`) by recency, normalises to the best = 1.0,
/// sorts, and applies the query's limit.
fn rank<T>(sessions: &mut Vec<(SessionHits, T)>, query: &Query, now: DateTime<Utc>) {
    for (s, _) in sessions.iter_mut() {
        let age_days = (now - s.session.updated).num_seconds().max(0) as f32 / 86_400.0;
        s.relevance *= 0.5 + 0.5 * (-age_days / 30.0).exp2();
    }
    let top = sessions
        .iter()
        .map(|(s, _)| s.relevance)
        .fold(f32::MIN, f32::max);
    for (s, _) in sessions.iter_mut() {
        s.relevance = if top > 0.0 { s.relevance / top } else { 1.0 };
    }
    sessions.sort_by(|(a, _), (b, _)| {
        let (a_up, b_up) = (a.session.updated, b.session.updated);
        match query.sort {
            Sort::Relevance => b.relevance.total_cmp(&a.relevance).then(b_up.cmp(&a_up)),
            Sort::Newest => b_up.cmp(&a_up),
            Sort::Oldest => a_up.cmp(&b_up),
        }
        // Exact ties in a stable order, whatever order the sessions were found in.
        .then_with(|| a.session.key.cmp(&b.session.key))
    });
    if let Some(limit) = query.limit {
        sessions.truncate(limit);
    }
}

/// Groups ranked sessions, keeping their order; groups ordered by hit count.
fn group(sessions: Vec<SessionHits>, grouping: Grouping) -> Search {
    let mut groups: Vec<SessionGroup> = vec![];
    let mut by_label: HashMap<String, usize> = HashMap::new();
    // Local day labels per quarter hour of UTC: the zone lookup is slow, and every UTC offset
    // is a whole number of quarter hours, so a local day starts on a quarter hour.
    let mut days: HashMap<i64, String> = HashMap::new();
    for s in sessions {
        let (harness, label) = match grouping {
            Grouping::Day => {
                let label = days
                    .entry(s.session.updated.timestamp().div_euclid(900))
                    .or_insert_with(|| group_of(&s.session, grouping).1);
                (None, label.clone())
            }
            _ => group_of(&s.session, grouping),
        };
        let at = match by_label.get(&label) {
            Some(at) => *at,
            None => {
                by_label.insert(label.clone(), groups.len());
                groups.push(SessionGroup {
                    harness,
                    label,
                    hit_count: 0,
                    sessions: vec![],
                });
                groups.len() - 1
            }
        };
        groups[at].hit_count += s.hit_count;
        groups[at].sessions.push(s);
    }
    groups.sort_by(|a, b| {
        b.hit_count
            .cmp(&a.hit_count)
            .then(a.harness.cmp(&b.harness))
            .then(a.label.cmp(&b.label))
    });
    Search {
        hit_count: groups.iter().map(|g| g.hit_count).sum(),
        session_count: groups.iter().map(|g| g.sessions.len()).sum(),
        groups,
        partial: false,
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

/// Byte ranges of every term in `text`, sorted and merged; `None` unless every term appears.
/// A term matches case-sensitively when it is `case_sensitive`, else ignoring case.
pub(crate) fn literal_ranges(text: &str, terms: &[Term]) -> Option<Vec<Range<usize>>> {
    let mut folded: Option<Folded> = None;
    let mut ranges = vec![];
    for term in terms {
        let before = ranges.len();
        if term.case_sensitive {
            ranges.extend(
                text.match_indices(term.text.as_str())
                    .map(|(at, m)| at..at + m.len()),
            );
        } else {
            let folded = folded.get_or_insert_with(|| Folded::new(text));
            ranges.extend(folded.find(text, &term.text));
        }
        if ranges.len() == before {
            return None;
        }
    }
    Some(merge(ranges))
}

/// A text lowercased, with where each folded byte came from (`None`: ASCII, byte for byte).
struct Folded {
    text: String,
    origin: Option<Vec<usize>>,
}

impl Folded {
    fn new(text: &str) -> Folded {
        if text.is_ascii() {
            return Folded {
                text: text.to_ascii_lowercase(),
                origin: None,
            };
        }
        // Lowercase char by char, remembering where each folded byte came from.
        let mut folded = String::with_capacity(text.len());
        let mut origin = Vec::with_capacity(text.len() + 1);
        for (at, ch) in text.char_indices() {
            for lower in ch.to_lowercase() {
                let before = folded.len();
                folded.push(lower);
                origin.extend(std::iter::repeat_n(at, folded.len() - before));
            }
        }
        origin.push(text.len());
        Folded {
            text: folded,
            origin: Some(origin),
        }
    }

    /// Ranges in the original `text` of each match of the lowercase `term`.
    fn find(&self, text: &str, term: &str) -> Vec<Range<usize>> {
        let matches = self.text.match_indices(term);
        match &self.origin {
            None => matches.map(|(at, m)| at..at + m.len()).collect(),
            Some(origin) => {
                let end_of = |folded_end: usize| {
                    // The end of the original char that produced the last folded byte.
                    let start = origin[folded_end - 1];
                    start + text[start..].chars().next().map_or(0, char::len_utf8)
                };
                matches
                    .map(|(at, m)| origin[at]..end_of(at + m.len()))
                    .collect()
            }
        }
    }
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

/// The visible session with this key, if the index holds one.
pub(crate) fn session(conn: &Connection, key: &SessionKey) -> Result<Option<SessionSummary>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {SESSION_COLS} FROM sessions s WHERE s.visible = 1 AND s.harness = ?1 AND s.sid = ?2"
    ))?;
    let mut rows = stmt.query_map((key.harness.code(), &key.id), summary_from_row)?;
    Ok(rows.next().transpose()?)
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

pub(crate) fn time(ms: i64) -> DateTime<Utc> {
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
        removed: r.get(15)?,
    })
}
