//! Layout 4, Timeline: the search's sessions bucketed by local day (the prototype's `days`),
//! and the day/session selection.

use aigrep_core::SessionGroup;
use chrono::{DateTime, Local, NaiveDate, Timelike, Utc};
use ratatui::crossterm::event::KeyCode;

use super::App;

/// Days shown before the `older` row.
pub const DAYS: usize = 40;

/// One day row: its sessions as (group, session) indexes, by local start time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Day {
    /// `None` is the `older` row.
    pub date: Option<NaiveDate>,
    pub sessions: Vec<(usize, usize)>,
}

/// The selection and the first visible day (kept in view by the draw pass).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Timeline {
    pub day: usize,
    pub blk: usize,
    pub scroll: usize,
}

pub(crate) fn local(t: DateTime<Utc>) -> DateTime<Local> {
    t.with_timezone(&Local)
}

/// Today and the 39 days before it, newest first, then `older` when any session started
/// before them. Sessions dated after today (clock skew) land on today.
pub fn days(groups: &[SessionGroup], now: DateTime<Utc>) -> Vec<Day> {
    let today = local(now).date_naive();
    let mut out: Vec<Day> = (0..DAYS)
        .map(|i| Day {
            date: Some(today - chrono::Duration::days(i as i64)),
            sessions: vec![],
        })
        .collect();
    let mut older = vec![];
    for (g, group) in groups.iter().enumerate() {
        for (s, sr) in group.sessions.iter().enumerate() {
            let back = (today - local(sr.session.started).date_naive())
                .num_days()
                .max(0) as usize;
            match out.get_mut(back) {
                Some(day) => day.sessions.push((g, s)),
                None => older.push((g, s)),
            }
        }
    }
    let started = |&(g, s): &(usize, usize)| groups[g].sessions[s].session.started;
    for day in &mut out {
        day.sessions.sort_by_key(started);
    }
    if !older.is_empty() {
        older.sort_by_key(|k| std::cmp::Reverse(started(k)));
        out.push(Day {
            date: None,
            sessions: older,
        });
    }
    out
}

/// Where a session's block sits on a grid of `gw` cells starting at `gx0`: (x, width). The
/// width is proportional to the duration, at least 2 cells, and stops at the 24 h mark.
pub fn block(started: DateTime<Utc>, minutes: i64, gx0: i32, gw: i32) -> (i32, i32) {
    let t = local(started);
    let of_day = (t.hour() * 60 + t.minute()) as i64;
    let x = gx0 + (of_day * gw as i64 / 1440) as i32;
    let w = ((minutes.max(0) as f64 / 1440.0 * gw as f64).round() as i32).min(gx0 + gw - x);
    (x, w.max(2))
}

impl Timeline {
    /// Selects the day and block holding session (g, s).
    pub fn select(&mut self, days: &[Day], g: usize, s: usize) {
        for (d, day) in days.iter().enumerate() {
            if let Some(b) = day.sessions.iter().position(|&k| k == (g, s)) {
                self.day = d;
                self.blk = b;
                return;
            }
        }
    }

    /// The selected (group, session), clamped to what exists.
    pub fn current(&self, days: &[Day]) -> Option<(usize, usize)> {
        let day = days.get(self.day.min(days.len().checked_sub(1)?))?;
        let b = self.blk.min(day.sessions.len().checked_sub(1)?);
        day.sessions.get(b).copied()
    }

    /// `↑`/`↓`: the previous or next day, first session.
    pub fn move_day(&mut self, days: &[Day], d: isize) {
        let last = days.len().saturating_sub(1) as isize;
        self.day = (self.day.min(last as usize) as isize + d).clamp(0, last.max(0)) as usize;
        self.blk = 0;
    }

    /// `←`/`→`: the previous or next session on the day.
    pub fn move_blk(&mut self, days: &[Day], d: isize) {
        let n = days.get(self.day).map_or(0, |day| day.sessions.len());
        let last = n.saturating_sub(1) as isize;
        self.blk = (self.blk.min(last as usize) as isize + d).clamp(0, last) as usize;
    }
}

impl App {
    /// `↑↓`/`j k` by day, `←→`/`h l` by session; the rest acts like Results.
    pub(super) fn timeline_key(&mut self, code: KeyCode) {
        let days = self.timeline_days();
        match code {
            KeyCode::Down | KeyCode::Char('j') => self.timeline.move_day(&days, 1),
            KeyCode::Up | KeyCode::Char('k') => self.timeline.move_day(&days, -1),
            KeyCode::Right | KeyCode::Char('l') => self.timeline.move_blk(&days, 1),
            KeyCode::Left | KeyCode::Char('h') => self.timeline.move_blk(&days, -1),
            KeyCode::Char('n' | 'N') => {}
            _ => self.results_key(code),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn at(h: u32, m: u32) -> DateTime<Utc> {
        std::env::set_var("TZ", "UTC");
        Utc.with_ymd_and_hms(2026, 12, 10, h, m, 0).unwrap()
    }

    #[test]
    fn blocks_are_placed_by_start_time_and_sized_by_duration() {
        // 96 cells: 4 per hour.
        assert_eq!(block(at(0, 0), 60, 10, 96), (10, 4));
        assert_eq!(block(at(12, 0), 360, 10, 96), (58, 24));
        assert_eq!(block(at(6, 30), 0, 10, 96), (36, 2), "at least 2 cells");
        assert_eq!(block(at(22, 0), 600, 10, 96), (98, 8), "stops at 24 h");
    }

    #[test]
    fn moving_clamps_to_the_days_and_sessions() {
        let days = vec![
            Day {
                date: None,
                sessions: vec![(0, 0), (0, 1)],
            },
            Day {
                date: None,
                sessions: vec![],
            },
        ];
        let mut t = Timeline::default();
        t.move_blk(&days, 1);
        t.move_blk(&days, 1);
        assert_eq!(t.current(&days), Some((0, 1)));
        t.move_day(&days, 1);
        t.move_day(&days, 1);
        assert_eq!((t.day, t.blk), (1, 0));
        assert_eq!(t.current(&days), None);
        t.move_blk(&days, 1);
        assert_eq!(t.blk, 0);
        t.move_day(&days, -5);
        assert_eq!(t.current(&days), Some((0, 0)));
    }
}
