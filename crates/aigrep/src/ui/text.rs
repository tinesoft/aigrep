//! Highlighted text: query tokens (the prototype's query drawing and `hlQuery`) and hit
//! snippets with their match ranges (`rich`/`drawCells`).

use std::ops::Range;

use aigrep_core::{tokenize, MatchMode, TokenKind};
use chrono::{DateTime, Utc};
use ratatui::style::Color;

use super::canvas::Canvas;

/// Every facet's `key:` and what the query box offers while it is typed (the prototype's
/// `FACET_VALS`), in the order a prefix picks from.
const FACET_VALUES: [(&str, &str); 8] = [
    ("harness:", "cla · cdx · cur · … (3-letter codes)"),
    ("role:", "user · agent · tool · shell · diff · code"),
    ("after:", "7d · 2w · 3m · 2026-12-01"),
    ("before:", "7d · 2w · 3m · 2026-12-01"),
    ("project:", "any part of the folder"),
    ("branch:", "any part of the name"),
    ("model:", "any part of the name"),
    ("removed:", "yes only removed sessions · no leave them out"),
];

/// The facet being typed at the end of `query`, as `key:` and its values: once its `:` is
/// there, or from the second letter of its name (the prototype's `facetHint`).
pub fn facet_hint(query: &str) -> Option<(&'static str, &'static str)> {
    let word = query.rsplit(char::is_whitespace).next()?;
    let word = word.strip_prefix('-').unwrap_or(word).to_ascii_lowercase();
    let typed = match word.find(':') {
        Some(colon) => &word[..=colon],
        None if word.len() > 1 => &word,
        None => return None,
    };
    FACET_VALUES
        .into_iter()
        .find(|(key, _)| key.starts_with(typed))
}

/// Draws the query bar's text from `x`, at most `max` cells; returns the column after it.
/// Facet keys in accent, values in fg, invalid tokens in bad, free text bold (info in regex
/// mode, bad when the regex doesn't compile).
#[allow(clippy::too_many_arguments)]
pub fn query(
    c: &mut Canvas,
    x: i32,
    y: i32,
    text: &str,
    mode: MatchMode,
    regex_error: bool,
    max: i32,
    bg: Color,
) -> i32 {
    let p = c.p;
    let mut styled: Vec<(char, Color, bool)> = vec![];
    let mut at = 0;
    let gap = |styled: &mut Vec<(char, Color, bool)>, s: &str| {
        for ch in s.chars() {
            styled.push((ch, if ch == ',' { p.faint } else { p.fg }, false));
        }
    };
    for t in tokenize(text, mode) {
        gap(&mut styled, &text[at..t.span.start]);
        let (fg, bold) = match t.kind {
            TokenKind::FacetKey => (p.accent, true),
            TokenKind::FacetValue => (p.fg, false),
            TokenKind::Invalid { .. } => (p.bad, true),
            TokenKind::Text if regex_error => (p.bad, true),
            TokenKind::Text if mode == MatchMode::Regex => (p.info, true),
            TokenKind::Text => (p.fg, true),
        };
        styled.extend(text[t.span.clone()].chars().map(|ch| (ch, fg, bold)));
        at = t.span.end;
    }
    gap(&mut styled, &text[at..]);
    let mut qx = x;
    for (ch, fg, bold) in styled {
        if qx - x >= max {
            break;
        }
        if ch != ' ' {
            c.put(qx, y, ch, fg, Some(bg), bold);
        }
        qx += 1;
    }
    qx
}

/// A suggestion's query, at most `w` cells, ending in `…` when cut (the prototype's
/// `hlQuery`). Returns its width.
#[allow(clippy::too_many_arguments)]
pub fn suggestion(
    c: &mut Canvas,
    x: i32,
    y: i32,
    text: &str,
    mode: MatchMode,
    w: i32,
    bg: Option<Color>,
    selected: bool,
) -> i32 {
    let p = c.p;
    let fg = if selected { p.sel_fg } else { p.fg };
    let mut styled: Vec<(char, Color, bool)> = vec![];
    let mut at = 0;
    for t in tokenize(text, mode) {
        styled.extend(text[at..t.span.start].chars().map(|ch| (ch, fg, false)));
        let (col, bold) = match t.kind {
            TokenKind::FacetKey => (p.accent, true),
            TokenKind::FacetValue => (fg, false),
            _ => (fg, selected),
        };
        styled.extend(text[t.span.clone()].chars().map(|ch| (ch, col, bold)));
        at = t.span.end;
    }
    styled.extend(text[at..].chars().map(|ch| (ch, fg, false)));
    let cut = styled.len() as i32 > w;
    let n = (styled.len() as i32).min(w).max(0);
    for (i, (ch, col, bold)) in styled.into_iter().take(n as usize).enumerate() {
        let ch = if cut && i as i32 == n - 1 { '…' } else { ch };
        c.put(x + i as i32, y, ch, col, bg, bold);
    }
    n
}

/// One line of a message for a list row: the line holding the first match (else the first
/// non-blank line), trimmed, with the ranges moved onto it.
pub fn one_line(text: &str, ranges: &[Range<usize>]) -> (String, Vec<Range<usize>>) {
    let mut start = 0;
    let mut chosen = None;
    let mut first_nonblank = None;
    for line in text.split('\n') {
        let end = start + line.len();
        if first_nonblank.is_none() && !line.trim().is_empty() {
            first_nonblank = Some(start..end);
        }
        if chosen.is_none()
            && ranges
                .first()
                .is_some_and(|r| r.start >= start && r.start <= end)
        {
            chosen = Some(start..end);
        }
        start = end + 1;
    }
    let line = chosen.or(first_nonblank).unwrap_or(0..0);
    let raw = &text[line.clone()];
    let lead = raw.len() - raw.trim_start().len();
    let from = line.start + lead;
    let body = raw.trim().to_string();
    let to = from + body.len();
    let moved = ranges
        .iter()
        .filter(|r| r.start < to && r.end > from)
        .map(|r| r.start.max(from) - from..r.end.min(to) - from)
        .collect();
    (body, moved)
}

/// Draws `text` with its match ranges in accent bold and redacted secrets in warn, at most `w`
/// cells, ending in `…` when cut. When the first match would fall past a third of the width, the
/// start is cut (`…`) so the match shows. Returns the cells drawn.
#[allow(clippy::too_many_arguments)]
pub fn rich(
    c: &mut Canvas,
    x: i32,
    y: i32,
    text: &str,
    ranges: &[Range<usize>],
    w: i32,
    fg: Color,
    bg: Option<Color>,
) -> i32 {
    if w <= 0 {
        return 0;
    }
    let p = c.p;
    let mut cells: Vec<(char, Color, bool)> = vec![];
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    for (i, &(b, ch)) in chars.iter().enumerate() {
        let matched = ranges.iter().any(|r| r.contains(&b));
        let secret = ch == '█' || (ch == '…' && chars.get(i + 1).is_some_and(|(_, n)| *n == '█'));
        let style = if matched {
            (p.accent, true)
        } else if secret {
            (p.warn, false)
        } else {
            (fg, false)
        };
        let ch = if ch == '\t' || ch == '\n' { ' ' } else { ch };
        cells.push((ch, style.0, style.1));
    }
    let first = ranges
        .first()
        .and_then(|r| chars.iter().position(|(b, _)| *b >= r.start))
        .unwrap_or(0) as i32;
    if first > w / 3 && cells.len() as i32 > w {
        let skip = (first - w / 4).min(cells.len() as i32 - w + 1).max(1) as usize;
        cells.drain(..skip);
        cells.insert(0, ('…', fg, false));
    }
    let cut = cells.len() as i32 > w;
    let n = (cells.len() as i32).min(w);
    for (i, (ch, col, bold)) in cells.into_iter().take(n as usize).enumerate() {
        let ch = if cut && i as i32 == n - 1 { '…' } else { ch };
        c.put(x + i as i32, y, ch, col, bg, bold);
    }
    n
}

/// Marks removed sessions, in the warning colour. The reason they can't be resumed or revealed is
/// [`aigrep_core::actions::REMOVED_WHY`].
pub const REMOVED_GLYPH: &str = "⊘";
/// The mark on a removed session.
pub const REMOVED_MARK: &str = "⊘ removed";

/// `1 hit`, `1,284 hits`.
pub fn plural(n: usize, word: &str) -> String {
    format!("{} {word}{}", thousands(n), if n == 1 { "" } else { "s" })
}

/// Semantic coverage as a whole percentage, rounded down: 100% only once every Message has a
/// vector.
pub fn coverage_pct(s: &aigrep_core::semantic::SemanticStatus) -> u32 {
    (s.coverage() * 100.0).floor() as u32
}

/// A result count: `4,812`, or `≥4,812` when the search was `partial` (a lower bound).
pub fn count(n: usize, partial: bool) -> String {
    if partial {
        format!("≥{}", thousands(n))
    } else {
        thousands(n)
    }
}

/// `4,812`.
pub fn thousands(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// `2h`, `yday`, `3d` (recent searches).
pub fn ago_short(now: DateTime<Utc>, t: DateTime<Utc>) -> String {
    let mins = (now - t).num_minutes().max(0);
    match mins {
        0..=59 => format!("{mins}m"),
        60..=1439 => format!("{}h", mins / 60),
        1440..=2879 => "yday".into(),
        _ => format!("{}d", mins / 1440),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_get_thousands_separators() {
        assert_eq!(thousands(4812), "4,812");
        assert_eq!(thousands(1284000), "1,284,000");
        assert_eq!(plural(1, "hit"), "1 hit");
        assert_eq!(plural(1284, "hit"), "1,284 hits");
    }

    #[test]
    fn one_line_picks_the_line_with_the_first_match() {
        let text = "intro\n  the rate limit trips\nmore";
        let at = text.find("rate").unwrap();
        let (line, ranges) = one_line(text, std::slice::from_ref(&(at..at + 4)));
        assert_eq!(line, "the rate limit trips");
        assert_eq!(ranges, vec![4..8]);
    }

    #[test]
    fn one_line_without_ranges_is_the_first_non_blank_line() {
        assert_eq!(one_line("\n\n hello \nworld", &[]).0, "hello");
    }
}
