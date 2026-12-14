//! The transcript reader's state (the prototype's `rid`/`rHit`/`rScroll`): one session's
//! messages, its hits in message order, the current hit and the scroll position.

use std::collections::HashMap;
use std::ops::Range;

use aigrep_core::{SessionHits, SessionSummary, Transcript};

use super::Screen;
use ratatui::crossterm::event::KeyCode;

use super::{App, Modal};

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
    pub fn new(sr: &SessionHits, hit: usize, transcript: Transcript, prev: Screen) -> Self {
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

impl App {
    pub(super) fn reader_key(&mut self, code: KeyCode) {
        let Some(r) = &mut self.reader else {
            self.screen = Screen::Results;
            return;
        };
        let page = PAGE as isize;
        match code {
            KeyCode::Char('n') => r.step_hit(1),
            KeyCode::Char('N') => r.step_hit(-1),
            KeyCode::Down | KeyCode::Char('j') => r.scroll_by(1),
            KeyCode::Up | KeyCode::Char('k') => r.scroll_by(-1),
            KeyCode::PageDown | KeyCode::Char(' ') => r.scroll_by(page),
            KeyCode::PageUp => r.scroll_by(-page),
            KeyCode::Home => r.scroll_by(isize::MIN / 2),
            KeyCode::End => r.scroll_by(isize::MAX / 2),
            KeyCode::Esc => self.close_reader(),
            KeyCode::Enter => self.enter(),
            KeyCode::Char('r') => self.resume(),
            KeyCode::Char('e') => self.open_editor(),
            KeyCode::Char('w') => self.open_pane(),
            KeyCode::Char('t') => self.toggle_theme(),
            KeyCode::Char('A') => self.cycle_accent(),
            KeyCode::Char('?') => self.modals.push(Modal::Help),
            KeyCode::Char('q') => self.modals.push(Modal::Quit),
            KeyCode::Char('y') => self.copy_path(),
            KeyCode::Char('c') => self.copy_code(),
            KeyCode::Char('p') => self.copy_prompt(),
            KeyCode::Char('x') => self.open_export(),
            KeyCode::Char('R') => self.toggle_reveal(),
            _ => {}
        }
    }

    /// Opens the reader on the selected hit's session, at that hit (the prototype's
    /// `openReader`).
    pub(super) fn open_reader(&mut self) {
        let Some(pos) = self.current() else {
            return;
        };
        self.reader = Some(self.reader_at(pos.group, pos.session, pos.hit, self.screen));
        self.screen = Screen::Reader;
    }

    /// A reader on a result session at hit `h`, with every hit of the session for `n`/`N`
    /// (a capped query keeps only the first few).
    pub(crate) fn reader_at(&self, g: usize, s: usize, h: usize, prev: Screen) -> Reader {
        let sr = &self.outcome.groups()[g].sessions[s];
        let transcript = self.core.transcript(&sr.session.key).unwrap_or_default();
        let mut r = if sr.hits.len() >= sr.hit_count {
            Reader::new(sr, h, transcript, prev)
        } else {
            let mut full = sr.clone();
            full.hits = self
                .core
                .session_hits(&sr.session.key, &self.search_query())
                .unwrap_or_else(|_| sr.hits.clone());
            Reader::new(&full, h, transcript, prev)
        };
        self.unredact(&mut r);
        r
    }

    /// `esc`: back to the layout the reader was opened from.
    pub(super) fn close_reader(&mut self) {
        if let Some(r) = self.reader.take() {
            self.screen = r.prev;
        }
    }

    pub fn reader(&self) -> Option<&Reader> {
        self.reader.as_ref()
    }
}
