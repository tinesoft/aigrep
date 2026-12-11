//! Queries over the index: literal matching, hit ranges and relevance.

use std::collections::HashMap;
use std::ops::Range;
use std::path::PathBuf;

use chrono::{DateTime, TimeZone, Utc};
use rusqlite::{Connection, Row};
use serde::Serialize;

use crate::model::{HarnessId, Hit, Role, SessionKey, SessionKind};
use crate::Result;

/// What the user searches for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Query {
    pub text: String,
}

impl Query {
    /// Literal mode: every whitespace-separated term must appear in one message, in any order,
    /// ignoring case.
    pub fn literal(text: impl Into<String>) -> Self {
        Query { text: text.into() }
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
    pub harness: Option<HarnessId>,
    pub label: String,
    pub hit_count: usize,
    /// Best relevance first.
    pub sessions: Vec<SessionResult>,
}

/// Grouped by harness; groups ordered by hit count.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct SearchResults {
    pub groups: Vec<ResultGroup>,
    pub hit_count: usize,
    pub session_count: usize,
}

/// Terms shorter than this can't use the trigram index, so they are matched by a scan.
const TRIGRAM: usize = 3;

pub(crate) fn search(
    conn: &Connection,
    query: &Query,
    now: DateTime<Utc>,
) -> Result<SearchResults> {
    let terms: Vec<String> = query
        .text
        .split_whitespace()
        .map(str::to_lowercase)
        .collect();
    if terms.is_empty() {
        return Ok(SearchResults::default());
    }
    let indexed: Vec<&String> = terms
        .iter()
        .filter(|t| t.chars().count() >= TRIGRAM)
        .collect();
    let select =
        "SELECT m.session, m.idx, m.role, m.ts, m.model, m.text, s.harness, s.sid, s.synthetic_id,
            s.store, s.source_path, s.project, s.title, s.branch, s.models, s.started, s.updated,
            s.kind, s.parent, s.resume_off";
    let rows: Vec<(Candidate, f32)> = if indexed.is_empty() {
        let sql = format!(
            "{select} FROM messages m JOIN sessions s ON s.id = m.session WHERE s.visible = 1"
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map([], |r| Ok((Candidate::from_row(r)?, 1.0)))?;
        rows.collect::<rusqlite::Result<_>>()?
    } else {
        let expr = indexed
            .iter()
            .map(|t| format!("\"{}\"", t.replace('"', "\"\"")))
            .collect::<Vec<_>>()
            .join(" AND ");
        let sql = format!(
            "{select}, bm25(messages_fts) FROM messages_fts
             JOIN messages m ON m.id = messages_fts.rowid JOIN sessions s ON s.id = m.session
             WHERE messages_fts MATCH ?1 AND s.visible = 1"
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map([expr], |r| {
            Ok((Candidate::from_row(r)?, -r.get::<_, f64>(20)? as f32))
        })?;
        rows.collect::<rusqlite::Result<_>>()?
    };

    let mut sessions: HashMap<i64, SessionResult> = HashMap::new();
    for (c, score) in rows {
        let Some(ranges) = literal_ranges(&c.text, &terms) else {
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
                score,
            },
            role: c.role,
            ts: c.ts,
            model: c.model,
            text: c.text,
        });
    }
    Ok(rank(sessions.into_values().collect(), now))
}

fn rank(mut sessions: Vec<SessionResult>, now: DateTime<Utc>) -> SearchResults {
    for s in &mut sessions {
        s.hits.sort_by_key(|h| h.hit.msg_idx);
        let best = s.hits.iter().map(|h| h.hit.score).fold(f32::MIN, f32::max);
        let age_days = (now - s.session.updated).num_seconds().max(0) as f32 / 86_400.0;
        s.relevance = best * (0.5 + 0.5 * (-age_days / 30.0).exp2());
    }
    let top = sessions
        .iter()
        .map(|s| s.relevance)
        .fold(f32::MIN, f32::max);
    for s in &mut sessions {
        s.relevance = if top > 0.0 { s.relevance / top } else { 1.0 };
    }
    sessions.sort_by(|a, b| {
        b.relevance
            .total_cmp(&a.relevance)
            .then(b.session.updated.cmp(&a.session.updated))
    });

    let mut groups: Vec<ResultGroup> = vec![];
    for s in sessions {
        let harness = s.session.key.harness;
        let group = match groups.iter_mut().position(|g| g.harness == Some(harness)) {
            Some(i) => &mut groups[i],
            None => {
                groups.push(ResultGroup {
                    harness: Some(harness),
                    label: harness.code().into(),
                    hit_count: 0,
                    sessions: vec![],
                });
                groups.last_mut().unwrap()
            }
        };
        group.hit_count += s.hits.len();
        group.sessions.push(s);
    }
    groups.sort_by(|a, b| {
        b.hit_count
            .cmp(&a.hit_count)
            .then(a.harness.cmp(&b.harness))
    });
    SearchResults {
        hit_count: groups.iter().map(|g| g.hit_count).sum(),
        session_count: groups.iter().map(|g| g.sessions.len()).sum(),
        groups,
    }
}

/// Byte ranges of every term in `text`, ignoring case, sorted and merged; `None` unless every term
/// appears.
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
    ranges.sort_by_key(|r| (r.start, r.end));
    let mut merged: Vec<Range<usize>> = vec![];
    for r in ranges {
        match merged.last_mut() {
            Some(last) if r.start <= last.end => last.end = last.end.max(r.end),
            _ => merged.push(r),
        }
    }
    Some(merged)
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

impl Candidate {
    fn from_row(r: &Row) -> rusqlite::Result<Self> {
        let harness = HarnessId::from_code(&r.get::<_, String>(6)?).unwrap_or(HarnessId::Cla);
        let key = |id: Option<String>| id.map(|id| SessionKey { harness, id });
        Ok(Candidate {
            session_row: r.get(0)?,
            idx: r.get(1)?,
            role: Role::from_name(&r.get::<_, String>(2)?).unwrap_or(Role::Tool),
            ts: r.get::<_, Option<i64>>(3)?.map(time),
            model: r.get(4)?,
            text: r.get(5)?,
            summary: SessionSummary {
                key: SessionKey {
                    harness,
                    id: r.get(7)?,
                },
                synthetic_id: r.get(8)?,
                store: r.get(9)?,
                source_path: PathBuf::from(r.get::<_, String>(10)?),
                project: r.get::<_, Option<String>>(11)?.map(PathBuf::from),
                title: r.get(12)?,
                branch: r.get(13)?,
                models: serde_json::from_str(&r.get::<_, String>(14)?).unwrap_or_default(),
                started: time(r.get(15)?),
                updated: time(r.get(16)?),
                kind: if r.get::<_, String>(17)? == "subagent" {
                    SessionKind::Subagent
                } else {
                    SessionKind::Main
                },
                parent: key(r.get(18)?),
                resume_off: r.get(19)?,
            },
        })
    }
}
