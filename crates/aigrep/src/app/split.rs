//! Layout 2, Split (the prototype's `splitSel`/`splitFocus`/`facetSel`, `splitList` and
//! `facetRows`): a facet sidebar whose rows rewrite the query, a flat hit list and a live
//! transcript of the selected hit.

use std::collections::HashMap;

use aigrep_core::config::After;
use aigrep_core::{HarnessId, MatchMode, Query, Role, Search, Sort};
use chrono::{DateTime, Duration, Utc};
use ratatui::crossterm::event::KeyCode;

use super::{App, Outcome, Reader, Screen};

/// Harness rows shown before `+ N more harnesses`.
const HARNESS_ROWS: usize = 5;
/// Project rows shown (checked ones are always added).
const PROJECT_ROWS: usize = 3;
/// The date radios: `after:` value, label, days.
pub const DATES: [(&str, &str, i64); 3] = [
    ("7d", "last 7 days", 7),
    ("30d", "last 30 days", 30),
    ("90d", "last 90 days", 90),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SplitFocus {
    Facets,
    #[default]
    Hits,
}

/// What a facet row shows next to its checkbox.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickLabel {
    Harness(HarnessId),
    Role(Role),
    Text(String),
}

/// A checkbox (or a date radio) that toggles one `key:value` in the query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pick {
    pub key: &'static str,
    pub value: String,
    pub label: PickLabel,
    pub radio: bool,
    pub on: bool,
    /// Hits with this value, counted as if the query had no `key:` facet.
    pub count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FacetRow {
    Section(&'static str),
    Pick(Pick),
    /// `+ N more harnesses`.
    More(usize),
    Gap,
}

#[derive(Default)]
pub struct Split {
    pub focus: SplitFocus,
    /// The selected hit, an index into `App::split_hits`.
    pub sel: usize,
    /// The selected facet, an index into the pick rows.
    pub facet_sel: usize,
    /// Facet rows for `(query, mode)`, recomputed when either changes.
    pub(crate) facets: Option<(String, MatchMode, Vec<FacetRow>)>,
    /// The live transcript's reader, kept while the session stays the same.
    pub(crate) live: Option<Reader>,
}

/// The values of the positive `key:` facets in the query (lowercased).
pub fn facet_values(query: &str, key: &str) -> Vec<String> {
    let prefix = format!("{key}:");
    query
        .split_whitespace()
        .filter_map(|p| p.to_lowercase().strip_prefix(&prefix).map(str::to_string))
        .flat_map(|vals| {
            vals.split(',')
                .filter(|v| !v.is_empty())
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Rewrites the query with the values of the `key:` facet changed by `f` (the prototype's
/// `setFacet`): the facet's tokens are dropped and, if `f` leaves values, one `key:v1,v2` is
/// appended.
pub fn set_facet(query: &str, key: &str, f: impl FnOnce(Vec<String>) -> Vec<String>) -> String {
    let prefix = format!("{key}:");
    let mut parts: Vec<String> = query
        .split_whitespace()
        .filter(|p| !p.to_lowercase().starts_with(&prefix))
        .map(str::to_string)
        .collect();
    let next = f(facet_values(query, key));
    if !next.is_empty() {
        parts.push(format!("{prefix}{}", next.join(",")));
    }
    parts.join(" ")
}

/// Toggles one value of a checkbox facet.
pub fn toggle_value(query: &str, key: &str, value: &str) -> String {
    set_facet(query, key, |mut cur| {
        match cur.iter().position(|v| v == value) {
            Some(i) => {
                cur.remove(i);
            }
            None => cur.push(value.to_string()),
        }
        cur
    })
}

/// Picks a date radio, or clears it when it is already picked.
pub fn pick_radio(query: &str, key: &str, value: &str) -> String {
    set_facet(query, key, |cur| {
        if cur.first().map(String::as_str) == Some(value) {
            vec![]
        } else {
            vec![value.to_string()]
        }
    })
}

/// The query without its positive `key:` facets, if it has any.
pub fn without_facet(query: &str, key: &str) -> Option<String> {
    (!facet_values(query, key).is_empty()).then(|| set_facet(query, key, |_| vec![]))
}

/// A project's facet value: its folder name, lowercased.
pub fn project_value(p: &std::path::Path) -> Option<String> {
    p.file_name().map(|n| n.to_string_lossy().to_lowercase())
}

/// Every hit of the results as `(group, session, hit)`, best session first (or by `updated`
/// when sorting by time), hits in message order. A session without hits loaded (a query without
/// terms, or one past the hit budget) is one `(group, session, 0)` entry.
pub fn hit_list(outcome: &Outcome, sort: Sort) -> Vec<(usize, usize, usize)> {
    let groups = outcome.groups();
    let mut sessions: Vec<(usize, usize)> = groups
        .iter()
        .enumerate()
        .flat_map(|(g, gr)| (0..gr.sessions.len()).map(move |s| (g, s)))
        .collect();
    let sr = |&(g, s): &(usize, usize)| &groups[g].sessions[s];
    match sort {
        Sort::Relevance => sessions.sort_by(|a, b| sr(b).relevance.total_cmp(&sr(a).relevance)),
        Sort::Newest => sessions.sort_by_key(|k| std::cmp::Reverse(sr(k).session.updated)),
        Sort::Oldest => sessions.sort_by_key(|k| sr(k).session.updated),
    }
    sessions
        .into_iter()
        .flat_map(|(g, s)| (0..groups[g].sessions[s].hits.len().max(1)).map(move |h| (g, s, h)))
        .collect()
}

/// Counts per value of a session-level facet key: a session adds its hits, or 1 when the query
/// has no terms (it lists sessions, not hits).
fn count_sessions<K: std::hash::Hash + Eq>(
    r: &Search,
    mut key: impl FnMut(&aigrep_core::SessionHits) -> Option<K>,
) -> HashMap<K, usize> {
    let mut out = HashMap::new();
    for s in r.groups.iter().flat_map(|g| &g.sessions) {
        if let Some(k) = key(s) {
            *out.entry(k).or_insert(0) += s.hit_count.max(1);
        }
    }
    out
}

/// Hit counts per role, over the hits loaded.
fn count_roles(r: &Search) -> HashMap<Role, usize> {
    let mut out = HashMap::new();
    for h in r
        .groups
        .iter()
        .flat_map(|g| &g.sessions)
        .flat_map(|s| &s.hits)
    {
        *out.entry(h.role).or_insert(0) += 1;
    }
    out
}

/// Builds the facet sidebar. `base(key)` gives the results to count a section's values in: the
/// query without that key's facet.
pub fn facet_rows(
    query: &str,
    now: DateTime<Utc>,
    base: &mut dyn FnMut(&str) -> Search,
) -> Vec<FacetRow> {
    let mut rows = vec![];

    // harness
    rows.push(FacetRow::Section("harness"));
    let on = facet_values(query, "harness");
    let counts = count_sessions(&base("harness"), |s| Some(s.session.key.harness));
    let mut hs: Vec<HarnessId> = HarnessId::ALL
        .into_iter()
        .filter(|h| counts.contains_key(h) || on.iter().any(|v| v == h.code()))
        .collect();
    hs.sort_by_key(|h| std::cmp::Reverse(counts.get(h).copied().unwrap_or(0)));
    let more = hs.len().saturating_sub(HARNESS_ROWS);
    let (shown, rest) = hs.split_at(hs.len().min(HARNESS_ROWS));
    let checked_rest = rest.iter().filter(|h| on.iter().any(|v| v == h.code()));
    for h in shown.iter().chain(checked_rest) {
        rows.push(FacetRow::Pick(Pick {
            key: "harness",
            value: h.code().to_string(),
            label: PickLabel::Harness(*h),
            radio: false,
            on: on.iter().any(|v| v == h.code()),
            count: counts.get(h).copied().unwrap_or(0),
        }));
    }
    let more = more
        - rest
            .iter()
            .filter(|h| on.iter().any(|v| v == h.code()))
            .count();
    if more > 0 {
        rows.push(FacetRow::More(more));
    }

    // role
    rows.push(FacetRow::Gap);
    rows.push(FacetRow::Section("role"));
    let on = facet_values(query, "role");
    let counts = count_roles(&base("role"));
    for r in Role::ALL {
        rows.push(FacetRow::Pick(Pick {
            key: "role",
            value: r.name().to_string(),
            label: PickLabel::Role(r),
            radio: false,
            on: on.iter().any(|v| v == r.name()),
            count: counts.get(&r).copied().unwrap_or(0),
        }));
    }

    // date
    rows.push(FacetRow::Gap);
    rows.push(FacetRow::Section("date"));
    let picked = facet_values(query, "after").into_iter().next();
    let r = base("after");
    for (v, label, days) in DATES {
        let since = now - Duration::days(days);
        let n = count_sessions(&r, |s| (s.session.updated >= since).then_some(()));
        rows.push(FacetRow::Pick(Pick {
            key: "after",
            value: v.to_string(),
            label: PickLabel::Text(label.to_string()),
            radio: true,
            on: picked.as_deref() == Some(v),
            count: n.get(&()).copied().unwrap_or(0),
        }));
    }

    // project
    rows.push(FacetRow::Gap);
    rows.push(FacetRow::Section("project"));
    let on = facet_values(query, "project");
    let counts = count_sessions(&base("project"), |s| {
        s.session.project.as_deref().and_then(project_value)
    });
    let mut ps: Vec<(String, usize)> = counts.into_iter().collect();
    ps.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let mut shown: Vec<(String, usize)> = ps.iter().take(PROJECT_ROWS).cloned().collect();
    for v in &on {
        if !shown.iter().any(|(p, _)| p == v) {
            let n = ps.iter().find(|(p, _)| p == v).map_or(0, |p| p.1);
            shown.push((v.clone(), n));
        }
    }
    for (p, n) in shown {
        rows.push(FacetRow::Pick(Pick {
            key: "project",
            on: on.contains(&p),
            value: p.clone(),
            label: PickLabel::Text(p),
            radio: false,
            count: n,
        }));
    }
    rows
}

/// The pick rows only (what `↑↓` moves over).
pub fn picks(rows: &[FacetRow]) -> Vec<&Pick> {
    rows.iter()
        .filter_map(|r| match r {
            FacetRow::Pick(p) => Some(p),
            _ => None,
        })
        .collect()
}

impl App {
    pub fn split(&self) -> &Split {
        &self.split
    }

    /// The Split hit list (the prototype's `splitList`).
    pub fn split_hits(&self) -> Vec<(usize, usize, usize)> {
        hit_list(&self.outcome, self.sort)
    }

    /// The selected Split hit, clamped to the list.
    pub(crate) fn split_index(&self) -> usize {
        self.split
            .sel
            .min(self.split_hits().len().saturating_sub(1))
    }

    pub(crate) fn split_current(&self) -> Option<(usize, usize, usize)> {
        self.split_hits().get(self.split_index()).copied()
    }

    /// The facet sidebar, cached until the next query run.
    pub fn facet_rows(&mut self) -> Vec<FacetRow> {
        if let Some((q, m, rows)) = &self.split.facets {
            if *q == self.query && *m == self.mode {
                return rows.clone();
            }
        }
        let current = self.outcome.results().cloned();
        let now = self.now();
        let (core, mode) = (&self.core, self.mode);
        let (case, after) = (self.config.search.case, self.config.search.after);
        let subagents = self.config.index.subagents;
        let search = |q: &str, after: After| {
            let query = Query::new(q, mode)
                .with_case(case)
                .with_default_after(after)
                .with_subagents(subagents);
            core.search_at(&query, now).unwrap_or_default()
        };
        // An empty query counts over every session. The date counts ignore the default range.
        let mut base = |key: &str| match (without_facet(&self.query, key), &current) {
            (None, _) if key == "after" => search(&self.query, After::Any),
            (None, Some(current)) => current.clone(),
            (None, None) => search(&self.query, after),
            (Some(q), _) if key == "after" => search(&q, After::Any),
            (Some(q), _) => search(&q, after),
        };
        let rows = facet_rows(&self.query, now, &mut base);
        self.split.facets = Some((self.query.clone(), self.mode, rows.clone()));
        rows
    }

    pub fn facet_picks(&mut self) -> Vec<Pick> {
        picks(&self.facet_rows()).into_iter().cloned().collect()
    }

    /// Toggles the selected facet and re-runs the query (the prototype's `applyFacet`).
    pub(crate) fn apply_facet(&mut self) {
        let Some(p) = self.facet_picks().get(self.split.facet_sel).cloned() else {
            return;
        };
        self.query = if p.radio {
            pick_radio(&self.query, p.key, &p.value)
        } else {
            toggle_value(&self.query, p.key, &p.value)
        };
        self.sel = None;
        self.split.sel = 0;
        self.run();
    }

    pub(crate) fn split_key(&mut self, code: KeyCode) {
        use SplitFocus::{Facets, Hits};
        match (self.split.focus, code) {
            (focus, KeyCode::Char('f')) => {
                self.split.focus = if focus == Facets { Hits } else { Facets }
            }
            (Facets, KeyCode::Esc | KeyCode::Right | KeyCode::Char('l')) => self.split.focus = Hits,
            (Facets, KeyCode::Left | KeyCode::Char('h')) => {}
            (Facets, KeyCode::Down | KeyCode::Char('j')) => {
                let n = self.facet_picks().len();
                self.split.facet_sel = (self.split.facet_sel + 1).min(n.saturating_sub(1));
            }
            (Facets, KeyCode::Up | KeyCode::Char('k')) => {
                self.split.facet_sel = self.split.facet_sel.saturating_sub(1)
            }
            (Facets, KeyCode::Enter | KeyCode::Char(' ')) => self.apply_facet(),
            (Hits, KeyCode::Down | KeyCode::Char('j' | 'n')) => {
                let n = self.split_hits().len();
                self.split.sel = (self.split_index() + 1).min(n.saturating_sub(1));
            }
            (Hits, KeyCode::Up | KeyCode::Char('k' | 'N')) => {
                self.split.sel = self.split_index().saturating_sub(1)
            }
            (Hits, KeyCode::Left | KeyCode::Char('h')) => self.split.focus = Facets,
            (Hits, KeyCode::Right | KeyCode::Char('l')) => {}
            (_, KeyCode::Char('g')) => {
                self.screen = Screen::Results;
                self.results_key(code);
            }
            _ => self.results_key(code),
        }
    }

    /// The live transcript's reader at the selected hit, taken out for the draw pass (which
    /// puts it back in `split.live`).
    pub(crate) fn take_live(&mut self) -> Option<Reader> {
        let (g, s, h) = self.split_current()?;
        let sr = &self.outcome.groups()[g].sessions[s];
        let mut live = match self.split.live.take() {
            Some(r) if r.session.key == sr.session.key => r,
            _ => self.reader_at(g, s, h, Screen::Split),
        };
        live.go_to_hit(h);
        self.reveal_live(&mut live);
        Some(live)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggling_a_checkbox_adds_and_removes_one_value() {
        assert_eq!(
            toggle_value("rate limit", "role", "user"),
            "rate limit role:user"
        );
        assert_eq!(
            toggle_value("rate limit role:user harness:cla", "role", "agent"),
            "rate limit harness:cla role:user,agent"
        );
        assert_eq!(
            toggle_value("rate limit role:user,agent", "role", "user"),
            "rate limit role:agent"
        );
        assert_eq!(
            toggle_value("x -role:tool", "role", "user"),
            "x -role:tool role:user"
        );
    }

    #[test]
    fn a_radio_replaces_the_value_or_clears_itself() {
        assert_eq!(
            pick_radio("rate limit after:90d", "after", "7d"),
            "rate limit after:7d"
        );
        assert_eq!(
            pick_radio("rate limit after:7d", "after", "7d"),
            "rate limit"
        );
    }

    #[test]
    fn without_facet_only_rewrites_queries_that_have_it() {
        assert_eq!(
            without_facet("a role:user b", "role").as_deref(),
            Some("a b")
        );
        assert_eq!(without_facet("a b", "role"), None);
    }
}
