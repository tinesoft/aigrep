//! Layout 3, Tree: harness › project › session › hit (the prototype's `treeRows`), always by
//! harness whatever the Results grouping, and the selection and fold state.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use aigrep_core::{HarnessId, ProjectInfo, SessionGroup, Sort};
use ratatui::crossterm::event::KeyCode;

/// One visible tree row. Sessions are (group, session) indexes into `outcome.groups()`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TreeRow {
    Harness {
        h: HarnessId,
        open: bool,
        sessions: Vec<(usize, usize)>,
        hits: usize,
    },
    /// `path` is `None` for `(no project)`.
    Project {
        h: HarnessId,
        path: Option<PathBuf>,
        open: bool,
        sessions: Vec<(usize, usize)>,
    },
    Session {
        g: usize,
        s: usize,
        open: bool,
    },
    Hit {
        g: usize,
        s: usize,
        h: usize,
    },
}

impl TreeRow {
    /// 0 harness … 3 hit.
    pub fn level(&self) -> usize {
        match self {
            TreeRow::Harness { .. } => 0,
            TreeRow::Project { .. } => 1,
            TreeRow::Session { .. } => 2,
            TreeRow::Hit { .. } => 3,
        }
    }

    /// The session the row stands for: its own, else the first under it.
    pub fn session(&self) -> Option<(usize, usize, usize)> {
        match self {
            TreeRow::Harness { sessions, .. } | TreeRow::Project { sessions, .. } => {
                sessions.first().map(|&(g, s)| (g, s, 0))
            }
            TreeRow::Session { g, s, .. } => Some((*g, *s, 0)),
            TreeRow::Hit { g, s, h } => Some((*g, *s, *h)),
        }
    }
}

/// The selection (`None` = the first hit row), the first visible row (kept in view by the draw
/// pass) and the rows the user opened or closed, by key.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tree {
    pub sel: Option<usize>,
    pub scroll: usize,
    pub open: HashMap<String, bool>,
}

fn row_key(groups: &[SessionGroup], row: &TreeRow) -> Option<String> {
    Some(match row {
        TreeRow::Harness { h, .. } => format!("h:{}", h.code()),
        TreeRow::Project { h, path, .. } => format!(
            "p:{}:{}",
            h.code(),
            path.as_ref()
                .map_or(String::new(), |p| p.display().to_string())
        ),
        TreeRow::Session { g, s, .. } => {
            let k = &groups[*g].sessions[*s].session.key;
            format!("t:{}:{}", k.harness.code(), k.id)
        }
        TreeRow::Hit { .. } => return None,
    })
}

/// Sessions in the order of the sort, bucketed by harness (most hits first) then by project
/// (first seen first). By default the first two harnesses are open, with their first project
/// and its first session.
pub fn rows(groups: &[SessionGroup], sort: Sort, open: &HashMap<String, bool>) -> Vec<TreeRow> {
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
    // harness → [(project, sessions)]
    type Projects = Vec<(Option<PathBuf>, Vec<(usize, usize)>)>;
    let mut harnesses: Vec<(HarnessId, usize, Projects)> = vec![];
    for k in sessions {
        let s = sr(&k);
        let h = s.session.key.harness;
        let i = match harnesses.iter().position(|x| x.0 == h) {
            Some(i) => i,
            None => {
                harnesses.push((h, 0, vec![]));
                harnesses.len() - 1
            }
        };
        let entry = &mut harnesses[i];
        entry.1 += s.hit_count;
        match entry.2.iter_mut().find(|p| p.0 == s.session.project) {
            Some(p) => p.1.push(k),
            None => entry.2.push((s.session.project.clone(), vec![k])),
        }
    }
    harnesses.sort_by_key(|x| std::cmp::Reverse(x.1));

    let is_open = |row: &TreeRow, def: bool| {
        row_key(groups, row)
            .and_then(|k| open.get(&k).copied())
            .unwrap_or(def)
    };
    let mut out = vec![];
    for (gi, (h, hits, projects)) in harnesses.into_iter().enumerate() {
        let mut row = TreeRow::Harness {
            h,
            open: false,
            sessions: projects.iter().flat_map(|p| p.1.clone()).collect(),
            hits,
        };
        let h_open = is_open(&row, gi < 2);
        if let TreeRow::Harness { open, .. } = &mut row {
            *open = h_open;
        }
        out.push(row);
        if !h_open {
            continue;
        }
        for (pi, (path, list)) in projects.into_iter().enumerate() {
            let mut row = TreeRow::Project {
                h,
                path,
                open: false,
                sessions: list.clone(),
            };
            let p_open = is_open(&row, gi < 2 && pi == 0);
            if let TreeRow::Project { open, .. } = &mut row {
                *open = p_open;
            }
            out.push(row);
            if !p_open {
                continue;
            }
            for (si, (g, s)) in list.into_iter().enumerate() {
                let probe = TreeRow::Session { g, s, open: false };
                let s_open = is_open(&probe, gi < 2 && pi == 0 && si == 0);
                out.push(TreeRow::Session { g, s, open: s_open });
                if s_open {
                    out.extend((0..groups[g].sessions[s].hits.len()).map(|h| TreeRow::Hit {
                        g,
                        s,
                        h,
                    }));
                }
            }
        }
    }
    out
}

impl Tree {
    /// The effective selection: the chosen row, else the first hit row.
    pub fn selected(&self, rows: &[TreeRow]) -> Option<usize> {
        let last = rows.len().checked_sub(1)?;
        Some(match self.sel {
            Some(s) => s.min(last),
            None => rows
                .iter()
                .position(|r| matches!(r, TreeRow::Hit { .. }))
                .unwrap_or(0),
        })
    }

    pub fn move_by(&mut self, rows: &[TreeRow], d: isize) {
        if let Some(s) = self.selected(rows) {
            self.sel = Some((s as isize + d).clamp(0, rows.len() as isize - 1) as usize);
        }
    }

    /// Opens or closes a row (hits have nothing to fold).
    pub fn toggle(&mut self, groups: &[SessionGroup], row: &TreeRow) {
        let open = match row {
            TreeRow::Harness { open, .. }
            | TreeRow::Project { open, .. }
            | TreeRow::Session { open, .. } => *open,
            TreeRow::Hit { .. } => return,
        };
        if let Some(k) = row_key(groups, row) {
            self.open.insert(k, !open);
        }
    }

    /// `h`/`←`: closes an open row, else selects its parent.
    pub fn left(&mut self, groups: &[SessionGroup], rows: &[TreeRow]) {
        let Some(sel) = self.selected(rows) else {
            return;
        };
        let row = &rows[sel];
        if !matches!(row, TreeRow::Hit { .. }) && is_open(row) {
            return self.toggle(groups, row);
        }
        let lvl = row.level();
        if let Some(i) = rows[..sel].iter().rposition(|r| r.level() < lvl) {
            self.sel = Some(i);
        }
    }

    /// `l`/`→`: opens a closed row, else steps down.
    pub fn right(&mut self, groups: &[SessionGroup], rows: &[TreeRow]) {
        let Some(sel) = self.selected(rows) else {
            return;
        };
        let row = &rows[sel];
        if !matches!(row, TreeRow::Hit { .. }) && !is_open(row) {
            return self.toggle(groups, row);
        }
        self.sel = Some((sel + 1).min(rows.len() - 1));
    }
}

fn is_open(row: &TreeRow) -> bool {
    matches!(
        row,
        TreeRow::Harness { open: true, .. }
            | TreeRow::Project { open: true, .. }
            | TreeRow::Session { open: true, .. }
    )
}

impl super::App {
    /// The Tree's visible rows for the current results.
    pub fn tree_rows(&self) -> Vec<TreeRow> {
        rows(self.outcome.groups(), self.sort, &self.tree.open)
    }

    pub fn tree(&self) -> &Tree {
        &self.tree
    }

    /// `↑↓`/`j k` move, `h l`/`←→` close/open or go to the parent/child, `a` the orphan
    /// modal; the rest acts like Results.
    pub(crate) fn tree_key(&mut self, code: KeyCode) {
        let rows = self.tree_rows();
        let groups = self.outcome.groups();
        match code {
            KeyCode::Down | KeyCode::Char('j') => self.tree.move_by(&rows, 1),
            KeyCode::Up | KeyCode::Char('k') => self.tree.move_by(&rows, -1),
            KeyCode::Left | KeyCode::Char('h') => self.tree.left(groups, &rows),
            KeyCode::Right | KeyCode::Char('l') => self.tree.right(groups, &rows),
            KeyCode::Char('a') => {
                if self
                    .acted_session()
                    .is_some_and(|s| self.orphan_of(&s).is_some())
                {
                    self.open_orphan();
                }
            }
            KeyCode::Char('n' | 'N' | 'g') => {}
            _ => self.results_key(code),
        }
    }

    /// A click selects a row; a second click on it opens or closes it.
    pub(crate) fn click_tree_row(&mut self, i: usize) {
        let rows = self.tree_rows();
        let Some(row) = rows.get(i) else { return };
        if self.tree.selected(&rows) == Some(i) {
            self.tree.toggle(self.outcome.groups(), row);
        } else {
            self.tree.sel = Some(i);
        }
    }

    /// The project's sessions, harnesses and last session across the whole index (cached
    /// until the indexer commits).
    pub fn project_info(&self, path: &Path) -> Option<ProjectInfo> {
        let mut cache = self.project_cache.borrow_mut();
        if cache.is_none() {
            let all = self.core.projects().unwrap_or_default();
            *cache = Some(all.into_iter().map(|p| (p.path.clone(), p)).collect());
        }
        cache.as_ref().and_then(|m| m.get(path).cloned())
    }

    /// The branch checked out in a project folder, read once per folder.
    pub fn checked_out(&self, path: &Path) -> Option<String> {
        self.heads
            .borrow_mut()
            .entry(path.to_path_buf())
            .or_insert_with(|| aigrep_core::actions::checked_out_branch(path))
            .clone()
    }
}
