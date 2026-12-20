//! Saved (`ctrl-s`) and recent searches, kept in the config file. Both show on the Start
//! screen and in the Tree's `Saved & recent searches` box, where a click loads them.

use crate::config::StoredSearch;

use super::{App, ToastKind};

/// Recent searches kept in the config, newest first.
pub const RECENT_MAX: usize = 20;

impl App {
    fn stored(&self) -> Option<StoredSearch> {
        let q = self.query.trim();
        (!q.is_empty()).then(|| StoredSearch {
            query: q.to_string(),
            mode: self.mode,
            at: None,
        })
    }

    /// `ctrl-s`: keeps the current query (newest first).
    pub(crate) fn save_search(&mut self) {
        let Some(s) = self.stored() else {
            return self.show_toast("nothing to save · type a query first", ToastKind::Warn);
        };
        let q = s.query.clone();
        if self
            .config
            .saved
            .iter()
            .any(|x| x.query == s.query && x.mode == s.mode)
        {
            return self.show_toast(&format!("already saved · {q}"), ToastKind::Info);
        }
        self.config.saved.insert(0, s);
        if self.save_config() {
            self.show_toast(&format!("saved search · {q}"), ToastKind::Good);
        }
    }

    /// A search the user ran: first in the recent list, once (unless remember searches is off).
    pub(crate) fn remember_search(&mut self) {
        if !self.config.privacy.history {
            return;
        }
        let Some(mut s) = self.stored() else { return };
        s.at = Some(self.now().to_rfc3339());
        self.config
            .recent
            .retain(|x| !(x.query == s.query && x.mode == s.mode));
        self.config.recent.insert(0, s);
        self.config.recent.truncate(RECENT_MAX);
        let _ = self.save_config();
    }

    /// A click on a saved or recent search: runs it in the current layout.
    pub(crate) fn load_query(&mut self, s: &StoredSearch) {
        self.query = s.query.clone();
        self.mode = super::tui_mode(s.mode);
        self.focus = false;
        self.sel = None;
        self.split.sel = 0;
        self.tree.sel = None;
        self.run();
        self.show_toast(&format!("loaded search · {}", s.query), ToastKind::Info);
    }
}
