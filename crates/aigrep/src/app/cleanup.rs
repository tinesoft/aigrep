//! Dropping removed sessions: the cleanup of Sources and the command palette, and
//! `[index] removed`, which asks the same before it becomes `delete`.
//!
//! The core reads `[index] removed` from `config.toml` at each rescan, so the file decides: the
//! App takes its value back after each rescan and before each save, and writes it only from
//! [`App::choose_removed`] and a confirmed cleanup.

use aigrep_core::config::Removed;
use aigrep_core::{HarnessId, RescanSummary};

use super::{App, Modal, Screen, ToastKind};
use crate::config::Config;
use crate::ui::text::plural;

/// A confirmed cleanup, until it is done.
pub(crate) struct Cleanup {
    /// It also set `[index] removed` to `delete`.
    setting: bool,
    /// Removed sessions a rescan dropped before the cleanup got to them.
    dropped: usize,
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

    /// Asks before dropping the removed sessions; `setting` when the `removed` setting asks, on
    /// its way to `delete`.
    pub(super) fn open_cleanup(&mut self, setting: bool) {
        self.read_removed_setting();
        self.stats = self.core.stats().unwrap_or_default();
        self.load_sources();
        if self.stats.removed == 0 {
            return self.show_toast("no removed sessions to clean up", ToastKind::Info);
        }
        self.modals.push(Modal::Cleanup { setting });
    }

    /// `enter` in the cleanup modal. The indexer drops the sessions when there is one, and
    /// reports back through [`App::cleaned_up`].
    pub(super) fn confirm_cleanup(&mut self, setting: bool) {
        self.modals.pop();
        if setting && !self.set_removed(Removed::Delete) {
            return;
        }
        if let Some(running) = &mut self.cleanup {
            running.setting |= setting;
            return;
        }
        self.cleanup = Some(Cleanup {
            setting,
            dropped: 0,
        });
        match &self.live.indexer {
            Some(ix) => ix.prune_removed(),
            None => {
                let result = self.core.prune_removed().map_err(|e| e.to_string());
                self.cleaned_up(result);
            }
        }
    }

    pub(super) fn cleaned_up(&mut self, result: Result<usize, String>) {
        let Some(cleanup) = self.cleanup.take() else {
            return;
        };
        self.sel = None;
        self.split.sel = 0;
        self.tree.sel = None;
        self.refresh();
        self.load_sources();
        self.leave_dropped_reader();
        match result {
            Ok(n) => {
                let mut text =
                    format!("dropped {}", plural(cleanup.dropped + n, "removed session"));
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
        if n == 0 {
            return;
        }
        if let Some(cleanup) = &mut self.cleanup {
            cleanup.dropped += n;
            return;
        }
        let dropped = plural(n, "removed session");
        self.show_toast(
            &format!("config.toml: removed = \"delete\" · dropped {dropped}"),
            ToastKind::Info,
        );
    }

    /// The `removed` row's new value: `delete` asks first while there are removed sessions.
    pub(super) fn choose_removed(&mut self, removed: Removed) {
        if removed == Removed::Delete && self.core.removed_count().is_ok_and(|n| n > 0) {
            return self.open_cleanup(true);
        }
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
