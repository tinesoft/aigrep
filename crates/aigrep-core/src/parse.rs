//! The query parser: query text → typed tokens (for the query bar) and facets (for the search).
//!
//! Facets (`-?key:v1,v2`) are parsed in every match mode. What the remaining free text means is up
//! to the match mode, see [`crate::query`].

use std::ops::Range;

use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde::{Deserialize, Serialize};

use crate::model::{HarnessId, Role};

/// How the free text of a query matches messages.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MatchMode {
    /// Terms ANDed within one message, `"…"` phrases, `-term` drops sessions.
    #[default]
    Literal,
    /// The free text is one regex pattern.
    Regex,
    /// The free text is one nucleo fuzzy pattern.
    Fuzzy,
    /// The free text is matched by meaning against user and agent messages (needs the Semantic
    /// model); facets, `"…"` and `-term` parse as in literal mode.
    Semantic,
}

impl MatchMode {
    /// Every mode, in `tab` order.
    pub const ALL: &'static [MatchMode] = &[
        MatchMode::Literal,
        MatchMode::Regex,
        MatchMode::Fuzzy,
        MatchMode::Semantic,
    ];

    pub fn name(self) -> &'static str {
        match self {
            MatchMode::Literal => "literal",
            MatchMode::Regex => "regex",
            MatchMode::Fuzzy => "fuzzy",
            MatchMode::Semantic => "semantic",
        }
    }

    pub fn from_name(name: &str) -> Option<MatchMode> {
        MatchMode::ALL.iter().copied().find(|m| m.name() == name)
    }
}

/// A piece of the query text. Bytes not covered by a token (whitespace, commas between facet
/// values) are separators.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    /// Byte range in the query text.
    pub span: Range<usize>,
    pub kind: TokenKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenKind {
    /// `key:` or `-key:`, colon included.
    FacetKey,
    /// One valid value of a facet.
    FacetValue,
    /// An invalid facet value, a facet with no value, or an unknown `key:` (literal and fuzzy
    /// modes). The TUI ignores it; the headless CLI refuses the query.
    Invalid { reason: String },
    /// Free text: its meaning depends on the match mode.
    Text,
}

/// Splits `text` into typed tokens, as the query bar colours them.
pub fn tokenize(text: &str, mode: MatchMode) -> Vec<Token> {
    parse(text, mode).tokens
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FacetKey {
    Harness,
    Role,
    After,
    Before,
    Project,
    Branch,
    Model,
    Removed,
}

/// A facet of the query syntax.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FacetInfo {
    /// `harness:`, colon included.
    pub key: &'static str,
    /// What its values can be, for whoever types one.
    pub values: &'static str,
    facet: FacetKey,
}

/// Every facet, in the order a typed prefix picks from.
pub const FACETS: [FacetInfo; 8] = {
    const fn facet(key: &'static str, facet: FacetKey, values: &'static str) -> FacetInfo {
        FacetInfo { key, values, facet }
    }
    [
        facet(
            "harness:",
            FacetKey::Harness,
            "cla · cdx · cur · … (3-letter codes)",
        ),
        facet(
            "role:",
            FacetKey::Role,
            "user · agent · tool · shell · diff · code",
        ),
        facet("after:", FacetKey::After, "7d · 2w · 3m · 2026-12-01"),
        facet("before:", FacetKey::Before, "7d · 2w · 3m · 2026-12-01"),
        facet("project:", FacetKey::Project, "any part of the folder"),
        facet("branch:", FacetKey::Branch, "any part of the name"),
        facet("model:", FacetKey::Model, "any part of the name"),
        facet(
            "removed:",
            FacetKey::Removed,
            "yes only removed sessions · no leave them out",
        ),
    ]
};

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum FacetValue {
    Harness(HarnessId),
    Role(Role),
    Time(When),
    /// Lowercased; matched as a substring, ignoring case.
    Text(String),
    /// `yes` or `no`.
    Flag(bool),
}

/// A point in time, relative to "now" until the query runs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum When {
    Ago(Duration),
    At(DateTime<Utc>),
}

impl When {
    pub(crate) fn resolve(self, now: DateTime<Utc>) -> DateTime<Utc> {
        match self {
            When::Ago(d) => now - d,
            When::At(t) => t,
        }
    }
}

/// One facet token with its valid values (matched as an OR).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Facet {
    pub negated: bool,
    pub key: FacetKey,
    pub values: Vec<FacetValue>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Parsed {
    pub tokens: Vec<Token>,
    pub facets: Vec<Facet>,
}

impl Parsed {
    /// Spans of the free-text tokens, in order.
    pub fn free_text(&self) -> impl Iterator<Item = Range<usize>> + '_ {
        self.tokens
            .iter()
            .filter(|t| t.kind == TokenKind::Text)
            .map(|t| t.span.clone())
    }
}

pub(crate) fn parse(text: &str, mode: MatchMode) -> Parsed {
    let mut parsed = Parsed {
        tokens: vec![],
        facets: vec![],
    };
    for span in split(text) {
        parse_token(text, span, mode, &mut parsed);
    }
    parsed
}

/// Whitespace-separated tokens; whitespace inside `"…"` doesn't split.
fn split(text: &str) -> Vec<Range<usize>> {
    let mut spans = vec![];
    let mut start = None;
    let mut quoted = false;
    for (at, ch) in text.char_indices() {
        if ch.is_whitespace() && !quoted {
            if let Some(s) = start.take() {
                spans.push(s..at);
            }
            continue;
        }
        start.get_or_insert(at);
        if ch == '"' {
            quoted = !quoted;
        }
    }
    if let Some(s) = start {
        spans.push(s..text.len());
    }
    spans
}

fn parse_token(text: &str, span: Range<usize>, mode: MatchMode, out: &mut Parsed) {
    let token = &text[span.clone()];
    let negated = token.starts_with('-');
    let body_at = span.start + usize::from(negated);
    let body = &text[body_at..span.end];
    let key = body
        .find(':')
        .map(|colon| &body[..colon])
        .filter(|k| !k.is_empty() && k.chars().all(|c| c.is_ascii_alphabetic()));
    let Some(key) = key else {
        out.tokens.push(Token {
            span,
            kind: TokenKind::Text,
        });
        return;
    };
    let lower = key.to_ascii_lowercase();
    let named = |f: &&FacetInfo| f.key.strip_suffix(':') == Some(&lower);
    let Some(&FacetInfo { facet, .. }) = FACETS.iter().find(named) else {
        let kind = if mode == MatchMode::Regex {
            TokenKind::Text
        } else {
            TokenKind::Invalid {
                reason: format!("unknown facet key `{key}`"),
            }
        };
        out.tokens.push(Token { span, kind });
        return;
    };

    let values_at = body_at + key.len() + 1;
    let values = value_spans(text, values_at..span.end);
    if values.is_empty() {
        out.tokens.push(Token {
            span,
            kind: TokenKind::Invalid {
                reason: format!("`{lower}:` needs a value"),
            },
        });
        return;
    }
    out.tokens.push(Token {
        span: span.start..values_at,
        kind: TokenKind::FacetKey,
    });
    let mut valid = vec![];
    for value_span in values {
        let raw = &text[value_span.clone()];
        let value = unquote(raw);
        let kind = match parse_value(facet, value) {
            Ok(v) => {
                valid.push(v);
                TokenKind::FacetValue
            }
            Err(reason) => TokenKind::Invalid { reason },
        };
        out.tokens.push(Token {
            span: value_span,
            kind,
        });
    }
    if !valid.is_empty() {
        out.facets.push(Facet {
            negated,
            key: facet,
            values: valid,
        });
    }
}

/// The non-empty comma-separated values in `span`, or one quoted value.
fn value_spans(text: &str, span: Range<usize>) -> Vec<Range<usize>> {
    let raw = &text[span.clone()];
    if raw.starts_with('"') {
        return if unquote(raw).is_empty() {
            vec![]
        } else {
            vec![span]
        };
    }
    let mut spans = vec![];
    let mut start = span.start;
    for part in raw.split(',') {
        if !part.is_empty() {
            spans.push(start..start + part.len());
        }
        start += part.len() + 1;
    }
    spans
}

/// `"x"` → `x` (the closing quote is optional).
pub(crate) fn unquote(s: &str) -> &str {
    match s.strip_prefix('"') {
        Some(rest) => rest.strip_suffix('"').unwrap_or(rest),
        None => s,
    }
}

fn parse_value(key: FacetKey, value: &str) -> Result<FacetValue, String> {
    let lower = value.to_lowercase();
    match key {
        FacetKey::Harness => HarnessId::from_code(&lower)
            .map(FacetValue::Harness)
            .ok_or_else(|| format!("unknown harness `{value}`")),
        FacetKey::Role => Role::from_name(&lower)
            .map(FacetValue::Role)
            .ok_or_else(|| {
                format!("unknown role `{value}` (user, agent, tool, shell, diff or code)")
            }),
        FacetKey::After | FacetKey::Before => {
            parse_when(&lower).map(FacetValue::Time).ok_or_else(|| {
                format!("`{value}` is not a duration (7d, 12h, 2w) or a date (2026-11-01)")
            })
        }
        FacetKey::Removed => match lower.as_str() {
            "yes" => Ok(FacetValue::Flag(true)),
            "no" => Ok(FacetValue::Flag(false)),
            _ => Err(format!("`{value}` is not yes or no")),
        },
        FacetKey::Project | FacetKey::Branch | FacetKey::Model => Ok(FacetValue::Text(lower)),
    }
}

/// The time an `after:`/`before:` value names, read as the search reads it at `now`; `None`
/// when it is not one. Case is ignored.
pub fn time_of(value: &str, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
    parse_when(&value.to_lowercase()).map(|w| w.resolve(now))
}

/// `12h`, `7d`, `2w`, an ISO date (UTC midnight) or an RFC 3339 time.
fn parse_when(value: &str) -> Option<When> {
    let (unit_at, _) = value.char_indices().last()?;
    if let Ok(n) = value[..unit_at].parse::<i64>() {
        let duration = match &value[unit_at..] {
            "h" => Duration::try_hours(n),
            "d" => Duration::try_days(n),
            "w" => Duration::try_weeks(n),
            _ => None,
        };
        return duration.map(When::Ago);
    }
    if let Ok(date) = NaiveDate::parse_from_str(value, "%Y-%m-%d") {
        return Some(When::At(date.and_hms_opt(0, 0, 0)?.and_utc()));
    }
    DateTime::parse_from_rfc3339(value)
        .ok()
        .map(|t| When::At(t.with_timezone(&Utc)))
}
