//! The Results layout's flat row list (the prototype's `flatRows`): group, session, hit and
//! "more" rows, shaped by folds and "load more".

use std::collections::HashMap;

use aigrep_core::{Grouping, ResultGroup, SearchResults, SessionResult};

/// What the last search produced.
#[derive(Debug, Clone, Default)]
pub enum Outcome {
    /// No free text to search for.
    #[default]
    Empty,
    Hits(SearchResults),
    /// An invalid regex, as shown in the query box (`invalid regex · …`).
    Error(String),
}

impl Outcome {
    pub fn results(&self) -> Option<&SearchResults> {
        match self {
            Outcome::Hits(r) => Some(r),
            _ => None,
        }
    }

    pub fn groups(&self) -> &[ResultGroup] {
        self.results().map_or(&[], |r| &r.groups)
    }
}

/// Sessions shown per group before "load more", and per "load more".
pub const SHOWN: usize = 3;
pub const MORE: usize = 5;
/// With no grouping, one long list.
pub const SHOWN_UNGROUPED: usize = 40;
/// Groups from this index on start folded.
pub const OPEN_GROUPS: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    Group { g: usize, folded: bool },
    Session { g: usize, s: usize, folded: bool },
    Hit { g: usize, s: usize, h: usize },
    More { g: usize, n: usize },
}

impl Row {
    pub fn group(&self) -> usize {
        match *self {
            Row::Group { g, .. }
            | Row::Session { g, .. }
            | Row::Hit { g, .. }
            | Row::More { g, .. } => g,
        }
    }
}

/// Fold and "load more" state, keyed like the prototype (`g:<label>`, `s:<harness>:<id>`).
#[derive(Debug, Clone, Default)]
pub struct Shape {
    pub fold: HashMap<String, bool>,
    pub more: HashMap<String, usize>,
}

pub fn group_key(g: &ResultGroup) -> String {
    format!("g:{}", g.label)
}

pub fn session_key(s: &SessionResult) -> String {
    format!("s:{}:{}", s.session.key.harness.code(), s.session.key.id)
}

impl Shape {
    pub fn group_folded(&self, g: &ResultGroup, idx: usize) -> bool {
        self.fold
            .get(&group_key(g))
            .copied()
            .unwrap_or(idx >= OPEN_GROUPS)
    }

    pub fn session_folded(&self, s: &SessionResult) -> bool {
        self.fold.get(&session_key(s)).copied().unwrap_or(false)
    }

    /// How many sessions of a group are shown.
    pub fn shown(&self, g: &ResultGroup, grouping: Grouping) -> usize {
        let base = if grouping == Grouping::None {
            SHOWN_UNGROUPED
        } else {
            SHOWN
        };
        let extra = self.more.get(&group_key(g)).copied().unwrap_or(0);
        g.sessions.len().min(base + extra)
    }

    pub fn rows(&self, groups: &[ResultGroup], grouping: Grouping) -> Vec<Row> {
        let mut rows = vec![];
        let none = grouping == Grouping::None;
        for (gi, g) in groups.iter().enumerate() {
            let folded = !none && self.group_folded(g, gi);
            if !none {
                rows.push(Row::Group { g: gi, folded });
            }
            if folded {
                continue;
            }
            let shown = self.shown(g, grouping);
            for (si, s) in g.sessions.iter().take(shown).enumerate() {
                let folded = self.session_folded(s);
                rows.push(Row::Session {
                    g: gi,
                    s: si,
                    folded,
                });
                if !folded {
                    rows.extend((0..s.hits.len()).map(|h| Row::Hit { g: gi, s: si, h }));
                }
            }
            if shown < g.sessions.len() {
                rows.push(Row::More {
                    g: gi,
                    n: g.sessions.len() - shown,
                });
            }
        }
        rows
    }
}
