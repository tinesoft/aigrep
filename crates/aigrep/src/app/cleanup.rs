//! Dropping removed sessions: the cleanup of Sources and the command palette, and
//! `[index] removed`, which asks the same before it becomes `delete`.
//!
//! The core reads `[index] removed` from `config.toml` at each rescan, so the file decides: the
//! App takes its value back after each rescan and before each save, and writes it only from
//! the `removed` row and a confirmed cleanup.

use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

use aigrep_core::config::Removed;
use aigrep_core::{DroppedSessions, HarnessId, RescanSummary};

use super::{App, Modal, Screen, ToastKind};
use crate::config::Config;
use crate::ui::text::plural;

/// Counting the sessions a switch to `delete` would drop, on a thread.
pub(super) struct Counting {
    result: Receiver<Result<DroppedSessions, String>>,
    /// Another modal kept the result waiting, so more sessions may have gone since.
    stale: bool,
}

/// A confirmed cleanup, until it is done.
pub(crate) struct Cleanup {
    /// It also set `[index] removed` to `delete`.
    setting: bool,
    /// Removed sessions dropped so far, by a rescan or an earlier cleanup.
    dropped: usize,
    /// How many times [`App::cleaned_up`] is still to be called.
    running: usize,
}

impl App {
    /// The removed sessions per harness, most first.
    pub(crate) fn removed_by_harness(&self) -> Vec<(HarnessId, usize)> {
        let mut out: Vec<_> = self
            .src
            .rows
            .iter()
            .filter(|s| s.removed > 0)
            .map(|s| (s.info.id, s.removed))
            .collect();
        out.sort_by_key(|&(_, n)| std::cmp::Reverse(n));
        out
    }

    /// What the cleanup modal asks about, per harness, most first. When the setting asks, that
    /// includes the sessions no rescan has marked removed yet.
    pub(crate) fn asked_to_drop(&self, setting: bool) -> Vec<(HarnessId, usize)> {
        if setting {
            self.removable.clone()
        } else {
            self.removed_by_harness()
        }
    }

    /// Asks before dropping the removed sessions.
    pub(super) fn open_cleanup(&mut self) {
        self.read_removed_setting();
        self.stats = self.core.stats().unwrap_or_default();
        self.load_sources();
        if self.stats.removed == 0 {
            return self.show_toast("no removed sessions to clean up", ToastKind::Info);
        }
        self.modals.push(Modal::Cleanup { setting: false });
    }

    /// `enter` in the cleanup modal. The indexer drops the sessions when there is one, and
    /// reports back through [`App::cleaned_up`].
    pub(super) fn confirm_cleanup(&mut self, setting: bool) {
        self.modals.pop();
        if setting && !self.set_removed(Removed::Delete) {
            return;
        }
        let cleanup = self.cleanup.get_or_insert(Cleanup {
            setting,
            dropped: 0,
            running: 0,
        });
        cleanup.setting |= setting;
        cleanup.running += 1;
        match &self.live.indexer {
            Some(ix) => {
                if setting {
                    // It drops the sessions no rescan has marked yet, and they are counted.
                    ix.rescan();
                }
                ix.prune_removed();
            }
            None => {
                let rescanned = match setting {
                    true => self.core.rescan(&mut |_| {}).map(|s| self.rescanned(&s)),
                    false => Ok(()),
                };
                let result = rescanned.and_then(|()| self.core.prune_removed());
                self.cleaned_up(result.map_err(|e| e.to_string()));
            }
        }
    }

    pub(super) fn cleaned_up(&mut self, result: Result<usize, String>) {
        let Some(mut cleanup) = self.cleanup.take() else {
            return;
        };
        cleanup.running -= 1;
        cleanup.dropped += result.as_ref().map_or(0, |n| *n);
        if cleanup.running > 0 {
            self.cleanup = Some(cleanup);
            return;
        }
        self.sel = None;
        self.split.sel = 0;
        self.tree.sel = None;
        self.refresh();
        self.load_sources();
        self.leave_dropped_reader();
        match result {
            Ok(_) => {
                let mut text = format!("dropped {}", plural(cleanup.dropped, "removed session"));
                if cleanup.setting && self.config.index.removed == Removed::Delete {
                    text += " · removed is now \"delete\"";
                }
                self.show_toast(&text, ToastKind::Good);
            }
            Err(e) => self.show_toast(
                &format!("couldn't drop the removed sessions · {e}"),
                ToastKind::Warn,
            ),
        }
    }

    /// The reader, open or behind Settings, gives way when its session was dropped.
    fn leave_dropped_reader(&mut self) {
        let Some(r) = &self.reader else { return };
        if !matches!(self.core.session(&r.session.key), Ok(None)) {
            return;
        }
        let prev = r.prev;
        self.reader = None;
        if self.screen == Screen::Reader {
            self.screen = prev;
        }
        if self.settings.back == Some(Screen::Reader) {
            self.settings.back = Some(prev);
        }
    }

    /// After a rescan: says how many kept sessions it dropped because `config.toml` now says
    /// `removed = "delete"`.
    pub(super) fn rescanned(&mut self, summary: &RescanSummary) {
        self.read_removed_setting();
        let n = summary.kept_sessions_deleted;
        if let Some(cleanup) = &mut self.cleanup {
            cleanup.dropped += n + summary.lost_sessions_deleted;
            return;
        }
        if n == 0 {
            return;
        }
        let dropped = plural(n, "removed session");
        self.show_toast(
            &format!("config.toml: removed = \"delete\" · dropped {dropped}"),
            ToastKind::Info,
        );
    }

    /// The `removed` row's new value: `delete` asks first when it would drop a session, marked
    /// removed or not yet. Counting them can read stores, so a thread does it, and
    /// [`App::counting_tick`] goes on from there.
    pub(super) fn choose_removed(&mut self, removed: Removed) {
        if removed == Removed::Keep {
            return self.switch_removed(removed);
        }
        if self.counting.is_some() {
            return self.show_toast("still counting the removed sessions", ToastKind::Info);
        }
        match self.core.reader() {
            Ok(core) => {
                let (tx, rx) = mpsc::channel();
                thread::spawn(move || {
                    // The App may have stopped waiting.
                    let _ = tx.send(core.removable().map_err(|e| e.to_string()));
                });
                self.counting = Some(Counting {
                    result: rx,
                    stale: false,
                });
            }
            Err(e) => self.not_counted(&e.to_string()),
        }
    }

    /// Once the sessions are counted: asks, or switches to `delete` when there are none. Leaving
    /// Settings before that calls the switch off, and a modal in the way has them counted again
    /// once it closes. Called on every tick.
    pub(super) fn counting_tick(&mut self) {
        let Some(counting) = &mut self.counting else {
            return;
        };
        if self.screen != Screen::Settings {
            self.counting = None;
            return;
        }
        if !self.modals.is_empty() {
            counting.stale = true;
            return;
        }
        if counting.stale {
            self.counting = None;
            return self.choose_removed(Removed::Delete);
        }
        let counted = match counting.result.try_recv() {
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("the count stopped".into()),
            Ok(counted) => counted,
        };
        self.counting = None;
        // `config.toml` may say `delete` by now.
        self.read_removed_setting();
        if self.config.index.removed == Removed::Delete {
            return;
        }
        match counted {
            Ok(sessions) if sessions.count() == 0 => self.switch_removed(Removed::Delete),
            Ok(sessions) => {
                self.removable = sessions.by_harness;
                self.modals.push(Modal::Cleanup { setting: true });
            }
            Err(e) => self.not_counted(&e),
        }
    }

    fn not_counted(&mut self, error: &str) {
        let text = format!("couldn't count the removed sessions · nothing changed · {error}");
        self.show_toast(&text, ToastKind::Warn);
    }

    fn switch_removed(&mut self, removed: Removed) {
        if self.set_removed(removed) {
            let text = match removed {
                Removed::Keep => "removed sessions are kept from now on",
                Removed::Delete => "each rescan now drops removed sessions",
            };
            self.show_toast(text, ToastKind::Info);
        }
    }

    /// Saves `[index] removed`; `false`, with the setting as it was, when it can't.
    fn set_removed(&mut self, removed: Removed) -> bool {
        let before = std::mem::replace(&mut self.config.index.removed, removed);
        let saved = self.write_config();
        if !saved {
            self.config.index.removed = before;
        }
        saved
    }

    /// Takes `[index] removed` from `config.toml`, as the core does.
    pub(super) fn read_removed_setting(&mut self) {
        self.config.index.removed = Config::load(&self.opts.config_path).index.removed;
    }
}
