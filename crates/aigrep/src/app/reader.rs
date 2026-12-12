//! The transcript reader's state (the prototype's `rid`/`rHit`/`rScroll`): one session's
//! messages, its hits in message order, the current hit and the scroll position.

use std::collections::HashMap;
use std::ops::Range;

use aigrep_core::{SessionResult, SessionSummary, Transcript};

use super::Screen;

/// Lines `PageDown`/`space` scroll by (the prototype's 15).
pub const PAGE: usize = 15;

pub struct Reader {
    pub session: SessionSummary,
    pub transcript: Transcript,
    /// `(msg idx, match ranges)` of every hit in the session, in message order.
    pub hits: Vec<(u32, Vec<Range<usize>>)>,
    /// The current hit, an index into `hits`.
    pub hit: usize,
    /// First visible line, once scrolled with `j`/`k`/`PageDown`; `None` puts the current hit a
    /// third of the way down.
    pub scroll: Option<usize>,
    /// The layout `esc` returns to.
    pub prev: Screen,
    /// Secret ranges by message `idx`, while the transcript shows revealed text.
    pub secrets: HashMap<u32, Vec<Range<usize>>>,
    /// Written by the draw pass: the first line shown, the line count and the body height.
    pub top: usize,
    pub lines: usize,
    pub height: usize,
}

impl Reader {
    pub fn new(sr: &SessionResult, hit: usize, transcript: Transcript, prev: Screen) -> Self {
        Reader {
            session: sr.session.clone(),
            transcript,
            hits: sr
                .hits
                .iter()
                .map(|h| (h.hit.msg_idx, h.hit.ranges.clone()))
                .collect(),
            hit: hit.min(sr.hits.len().saturating_sub(1)),
            scroll: None,
            prev,
            secrets: HashMap::new(),
            top: 0,
            lines: 0,
            height: 0,
        }
    }

    /// Shows `transcript` (revealed text), with its secrets marked.
    pub fn show_revealed(&mut self, transcript: Transcript) {
        self.secrets = transcript
            .messages
            .iter()
            .map(|m| (m.idx, aigrep_core::secrets(&m.text)))
            .filter(|(_, r)| !r.is_empty())
            .collect();
        self.transcript = transcript;
    }

    /// The `idx` of the message the current hit points at.
    pub fn current(&self) -> Option<u32> {
        self.hits.get(self.hit).map(|h| h.0)
    }

    /// `n`/`N`: the next or previous hit, wrapping.
    pub fn step_hit(&mut self, d: isize) {
        let n = self.hits.len() as isize;
        if n == 0 {
            return;
        }
        self.hit = (self.hit as isize + d).rem_euclid(n) as usize;
        self.scroll = None;
    }

    pub fn go_to_hit(&mut self, i: usize) {
        if i < self.hits.len() {
            self.hit = i;
            self.scroll = None;
        }
    }

    /// `j`/`k`/`PageDown`: scroll from where the last frame was, within the transcript.
    pub fn scroll_by(&mut self, d: isize) {
        let max = self.lines.saturating_sub(self.height) as isize;
        self.scroll = Some((self.top as isize + d).clamp(0, max) as usize);
    }
}
