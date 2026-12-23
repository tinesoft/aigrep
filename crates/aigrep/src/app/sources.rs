//! The Sources screen's state and keys: the harness table, its selection, and `enter`
//! reindexing one harness.

use aigrep_core::{HarnessId, Source};
use ratatui::crossterm::event::KeyCode;

use super::{App, Modal, Screen, ToastKind};
use crate::ui::text::plural;

/// How the index follows the stores while the TUI runs. Set by the watcher (ticket 08).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Watch {
    /// No watcher: the index is rescanned on start only.
    #[default]
    Off,
    /// Store roots are watched for changes.
    Live,
    /// Watching failed, so the rescan keys are polled every 30 s.
    Polling,
}

#[derive(Debug, Default)]
pub(crate) struct SourcesState {
    /// The selected row.
    pub sel: usize,
    /// First visible table row (kept in view by the draw pass).
    pub scroll: usize,
    /// Rows, refreshed when the screen opens and after a reindex.
    pub rows: Vec<Source>,
    /// The screen `esc` returns to.
    pub back: Option<Screen>,
    /// A harness to reindex on the next tick, and whether a frame showed it `indexing` yet.
    pub reindex: Option<(HarnessId, bool)>,
    pub watch: Watch,
}

impl App {
    /// Every registered harness, as last loaded.
    pub fn sources(&self) -> &[Source] {
        &self.src.rows
    }

    pub fn watch(&self) -> Watch {
        self.src.watch
    }

    /// Tells the TUI how the index follows the stores (shown in Sources).
    pub fn set_watch(&mut self, watch: Watch) {
        self.src.watch = watch;
    }

    /// The harness waiting to be reindexed, if any (drawn as `indexing`).
    pub(crate) fn reindexing(&self) -> Option<HarnessId> {
        self.src.reindex.map(|(h, _)| h)
    }

    pub(crate) fn mark_reindex_drawn(&mut self) {
        if let Some((_, drawn)) = &mut self.src.reindex {
            *drawn = true;
        }
    }

    pub(super) fn open_sources(&mut self) {
        if self.screen != Screen::Sources {
            self.src.back = Some(match self.screen {
                Screen::Start | Screen::Sources | Screen::Reader => Screen::Results,
                other => other,
            });
        }
        self.screen = Screen::Sources;
        self.focus = false;
        self.load_sources();
    }

    pub(super) fn load_sources(&mut self) {
        self.src.rows = self.core.sources().unwrap_or_default();
        self.src.sel = self.src.sel.min(self.src.rows.len().saturating_sub(1));
    }

    fn close_sources(&mut self) {
        self.screen = self.src.back.take().unwrap_or(Screen::Results);
    }

    /// `/` from Settings, Sources or the reader: back to the layout, with the query focused.
    pub(super) fn focus_query(&mut self) {
        if self.screen == Screen::Settings {
            self.close_settings();
        }
        match self.screen {
            Screen::Sources => self.close_sources(),
            Screen::Reader => self.close_reader(),
            _ => {}
        }
        self.focus = true;
    }

    pub(super) fn sources_key(&mut self, code: KeyCode) {
        let n = self.src.rows.len();
        match code {
            KeyCode::Down | KeyCode::Char('j') if n > 0 => {
                self.src.sel = (self.src.sel + 1).min(n - 1)
            }
            KeyCode::Up | KeyCode::Char('k') => self.src.sel = self.src.sel.saturating_sub(1),
            KeyCode::Enter => {
                if let Some(s) = self.src.rows.get(self.src.sel) {
                    self.src.reindex = Some((s.info.id, false));
                }
            }
            KeyCode::Char('D') => self.open_cleanup(false),
            KeyCode::Esc | KeyCode::Char('S') => self.close_sources(),
            KeyCode::Char(c @ '1'..='4') => {
                self.src.back = None;
                self.open_layout(c);
            }
            KeyCode::Char('/') => self.focus_query(),
            KeyCode::Char('t') => self.toggle_theme(),
            KeyCode::Char('A') => self.cycle_accent(),
            KeyCode::Char('?') => self.modals.push(Modal::Help),
            KeyCode::Char('q') => self.modals.push(Modal::Quit),
            _ => {}
        }
    }

    /// Runs a pending reindex once a frame has shown it: on the background indexer when there
    /// is one (it reports back through `harness_reindexed`), else right here.
    pub(super) fn sources_tick(&mut self) {
        let Some((h, true)) = self.src.reindex else {
            return;
        };
        if let Some(ix) = &self.live.indexer {
            if self.live.harness_pending != Some(h) {
                self.live.harness_pending = Some(h);
                ix.rescan_harness(h);
            }
            return;
        }
        let result = self
            .core
            .rescan_harness(h, &mut |_| {})
            .map_err(|e| e.to_string());
        let summary = result.as_ref().ok().copied();
        self.harness_reindexed(h, result.map(|_| ()));
        if let Some(summary) = summary {
            self.rescanned(&summary);
        }
    }

    pub(super) fn harness_reindexed(&mut self, h: HarnessId, result: Result<(), String>) {
        self.src.reindex = None;
        self.load_sources();
        self.stats = self.core.stats().unwrap_or_default();
        self.run();
        let Some(s) = self.src.rows.iter().find(|s| s.info.id == h) else {
            return;
        };
        let name = s.info.name;
        match result {
            Err(e) => self.show_toast(&format!("{name} · reindex failed · {e}"), ToastKind::Warn),
            Ok(_) if !s.found() => self.show_toast(
                &format!("{name} not found · nothing to index"),
                ToastKind::Warn,
            ),
            Ok(_) => {
                let text = format!("{name} reindexed · {}", plural(s.sessions, "session"));
                self.show_toast(&text, ToastKind::Good)
            }
        }
    }
}
