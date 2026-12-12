//! The Results layout's flat row list (the prototype's `flatRows`): group, session, hit and
//! "more" rows, shaped by folds and "load more".

use std::collections::HashMap;

use aigrep_core::Sort;
use aigrep_core::{Grouping, ResultGroup, SearchResults, SessionResult};
use ratatui::crossterm::event::KeyCode;

use super::{App, Modal, Screen, SplitFocus, ToastKind};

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

impl App {
    pub(super) fn results_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Char('/') => self.focus = true,
            KeyCode::Enter => self.cd(),
            KeyCode::Char('r') => self.resume(),
            KeyCode::Char('e') => self.open_editor(),
            KeyCode::Char('o') => self.open_pane(),
            KeyCode::Tab => self.cycle_mode(),
            KeyCode::Char('t') => self.toggle_theme(),
            KeyCode::Char('T') => self.cycle_accent(),
            KeyCode::Char('?') => self.modals.push(Modal::Help),
            KeyCode::Char('q') => self.modals.push(Modal::Quit),
            KeyCode::Char(c @ ('1'..='4' | 'i')) => self.open_layout(c),
            KeyCode::Esc => {
                if self.query.trim().is_empty() {
                    self.go_home();
                }
            }
            KeyCode::Char('s') => {
                self.sort = match self.sort {
                    Sort::Relevance => Sort::Newest,
                    Sort::Newest => Sort::Oldest,
                    Sort::Oldest => Sort::Relevance,
                };
                self.run();
                let name = self.sort.name();
                self.show_toast(&format!("sort · {name}"), ToastKind::Info);
            }
            KeyCode::Char('g') => {
                self.grouping = match self.grouping {
                    Grouping::Harness => Grouping::Project,
                    Grouping::Project => Grouping::Day,
                    Grouping::Day => Grouping::None,
                    Grouping::None => Grouping::Harness,
                };
                self.sel = None;
                self.shape.fold.clear();
                self.run();
            }
            KeyCode::Down | KeyCode::Char('j') => self.move_sel(1),
            KeyCode::Up | KeyCode::Char('k') => self.move_sel(-1),
            KeyCode::Char('n') => self.jump_hit(1),
            KeyCode::Char('N') => self.jump_hit(-1),
            KeyCode::Left | KeyCode::Char('h') => self.fold_left(),
            KeyCode::Right | KeyCode::Char('l') => self.unfold_right(),
            KeyCode::Char('v' | ' ') => self.open_reader(),
            KeyCode::Char('y') => self.copy_path(),
            KeyCode::Char('c') => self.copy_code(),
            KeyCode::Char('p') => self.copy_prompt(),
            KeyCode::Char('x') => self.open_export(),
            KeyCode::Char('R') => self.toggle_reveal(),
            KeyCode::Char('f') => {
                self.screen = Screen::Split;
                self.split.focus = SplitFocus::Facets;
            }
            _ => {}
        }
    }
}
