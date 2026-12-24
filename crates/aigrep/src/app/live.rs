//! Live indexing in the TUI: the [`Indexer`]'s events drive the splash, the status bar's index
//! meter and freshness, the Index block's `watching` line, Semantic coverage as background
//! embedding commits, and a debounced re-run of the current query through the App's own read
//! connection.

use std::time::{Duration, Instant};

use aigrep_core::{HarnessId, IndexEvent, IndexProgress, IndexState, Indexer, Trigger, Watching};

use super::{App, Modal, Screen, ToastKind, Watch};

/// Commits closer together than this re-run the query once.
const RERUN_DEBOUNCE: Duration = Duration::from_millis(100);
/// The splash moves on this many ticks (~700 ms) after indexing completes.
const SPLASH_LINGER: u64 = 6;

/// What the App knows about indexing.
pub struct Live {
    pub(crate) indexer: Option<Indexer>,
    /// The latest progress of the rescan running (or last run).
    pub(crate) progress: Option<IndexProgress>,
    pub(crate) indexing: bool,
    pub(crate) watching: Watching,
    /// Why the splash says the index is being rebuilt.
    pub(crate) rebuilding: Option<&'static str>,
    /// The screen the splash returns to.
    pub(crate) back_to: Screen,
    /// The tick at which the splash moves on by itself.
    pub(crate) leave_at: Option<u64>,
    /// A Sources reindex sent to the indexer, until it finishes.
    pub(crate) harness_pending: Option<HarnessId>,
    /// What to say once the rebuild the user agreed to at launch is done.
    rebuilt: Option<String>,
    /// The toast to show as soon as the splash is gone.
    after_splash: Option<String>,
    /// The trigger of the rescan running.
    running: Option<Trigger>,
    /// When a commit last changed the index, until the query re-runs.
    dirty: Option<Instant>,
}

impl Default for Live {
    fn default() -> Self {
        Live {
            indexer: None,
            progress: None,
            indexing: false,
            watching: Watching::Off,
            rebuilding: None,
            back_to: Screen::Start,
            leave_at: None,
            harness_pending: None,
            rebuilt: None,
            after_splash: None,
            running: None,
            dirty: None,
        }
    }
}

impl App {
    /// Hands the App the background indexer writing the index it reads.
    pub fn attach(&mut self, indexer: Indexer) {
        self.live.indexer = Some(indexer);
    }

    /// Shows `done` as a toast once the index is rebuilt and the splash gone. Not when the index
    /// turns out not to need a rebuild any more (another aigrep did it).
    pub fn announce_rebuild(&mut self, done: String) {
        self.live.rebuilt = Some(done);
    }

    /// `[index] watch`: starts or stops following the stores at once. Off shows at once too.
    pub(crate) fn follow_stores(&mut self, on: bool) {
        if let Some(ix) = &self.live.indexer {
            ix.follow(on);
        }
        if !on {
            self.index_event(IndexEvent::Watching(Watching::Off));
        }
    }

    pub fn live(&self) -> &Live {
        &self.live
    }

    /// The index meter: how far the running rescan is, else 1.
    pub fn index_fraction(&self) -> f32 {
        match &self.live.progress {
            Some(p) if self.live.indexing && p.total > 0 => p.done as f32 / p.total as f32,
            _ => 1.0,
        }
    }

    /// Applies one indexer event.
    pub fn index_event(&mut self, ev: IndexEvent) {
        match ev {
            IndexEvent::Started(why) => {
                self.live.indexing = true;
                self.live.running = Some(why);
                match why {
                    Trigger::Open(state) if state != IndexState::Existing => {
                        self.show_splash(why_rebuilt(state));
                    }
                    _ => {}
                }
            }
            IndexEvent::Progress(p) => {
                if p.done > 0 || self.live.progress.is_none() {
                    self.indexed_at = self.now();
                }
                self.live.progress = Some(p);
                self.live.dirty.get_or_insert_with(Instant::now);
            }
            IndexEvent::Finished(result) => {
                self.live.indexing = false;
                self.live.dirty.get_or_insert_with(Instant::now);
                let summary = result.as_ref().ok().copied();
                let running = self.live.running.take();
                let rebuilt = self.live.rebuilt.take();
                let opened = match running {
                    Some(Trigger::Open(state)) => why_rebuilt(state),
                    _ => None,
                };
                if result.is_ok() && opened.is_some() {
                    self.live.after_splash = rebuilt;
                }
                match running {
                    Some(Trigger::Harness(h)) if self.live.harness_pending == Some(h) => {
                        self.live.harness_pending = None;
                        self.harness_reindexed(h, result.map(|_| ()));
                    }
                    _ => {
                        if let Err(e) = result {
                            self.show_toast(&format!("indexing failed · {e}"), ToastKind::Warn);
                        }
                    }
                }
                if let Some(summary) = summary {
                    self.rescanned(&summary);
                }
                if self.screen == Screen::Splash {
                    self.live.leave_at = Some(self.tick + SPLASH_LINGER);
                }
            }
            IndexEvent::Watching(w) => {
                self.set_watch(match w {
                    Watching::Off => Watch::Off,
                    Watching::Live { .. } => Watch::Live,
                    Watching::Polling { .. } => Watch::Polling,
                });
                self.live.watching = w;
            }
            IndexEvent::Pruned(result) => self.cleaned_up(result),
            IndexEvent::Embedded { .. } => {
                self.semantic = self.core.semantic_status().ok().flatten();
                // More Messages have a vector: a semantic search finds more.
                if self.mode == aigrep_core::MatchMode::Semantic {
                    self.live.dirty.get_or_insert_with(Instant::now);
                }
            }
        }
    }

    /// Drains the indexer's events, re-runs the query once commits settle, and moves the splash
    /// on when it is due. Called on every tick.
    pub(crate) fn pump(&mut self) {
        while let Some(ev) = self.live.indexer.as_ref().and_then(Indexer::try_recv) {
            self.index_event(ev);
        }
        if self
            .live
            .dirty
            .is_some_and(|t| t.elapsed() >= RERUN_DEBOUNCE)
        {
            self.live.dirty = None;
            self.refresh();
        }
        if self.screen == Screen::Splash && self.live.leave_at.is_some_and(|t| self.tick >= t) {
            self.leave_splash();
        }
        if self.screen != Screen::Splash {
            if let Some(done) = self.live.after_splash.take() {
                self.show_toast(&done, ToastKind::Good);
            }
        }
    }

    /// Re-reads what the index changed: totals, the selected session's messages and the query.
    pub(super) fn refresh(&mut self) {
        self.stats = self.core.stats().unwrap_or_default();
        if self.screen == Screen::Sources || matches!(self.modal(), Some(Modal::Cleanup { .. })) {
            self.load_sources();
        }
        self.semantic = self.core.semantic_status().ok().flatten();
        // `aigrep index --no-semantic` ran meanwhile: back to literal.
        self.mode = self.runnable(self.mode);
        self.context = None;
        // The session being read may be a removed one by now.
        if let Some(r) = &mut self.reader {
            if let Ok(Some(s)) = self.core.session(&r.session.key) {
                r.session = s;
            }
        }
        self.check_projects();
        self.run();
    }

    fn show_splash(&mut self, rebuilding: Option<&'static str>) {
        if self.screen != Screen::Splash {
            self.live.back_to = self.screen;
        }
        self.live.rebuilding = rebuilding;
        self.live.leave_at = None;
        self.screen = Screen::Splash;
    }

    /// `ctrl-r`: the splash, and every store file read again.
    pub(crate) fn replay_splash(&mut self) {
        self.modals.clear();
        self.show_splash(None);
        match &self.live.indexer {
            Some(ix) => ix.reindex(),
            None => self.live.leave_at = Some(self.tick + SPLASH_LINGER),
        }
    }

    /// `esc`: start searching now (indexing goes on in the background).
    pub(crate) fn leave_splash(&mut self) {
        self.screen = self.live.back_to;
        if self.screen == Screen::Start {
            self.focus = true;
        }
        self.live.leave_at = None;
        self.live.rebuilding = None;
    }
}

/// What the splash says when opening replaced the index.
fn why_rebuilt(state: IndexState) -> Option<&'static str> {
    match state {
        IndexState::Existing | IndexState::Created => None,
        IndexState::Rebuilt => Some("index format changed · rebuilding"),
        IndexState::StartedOver => Some("index was damaged · rebuilding"),
    }
}
