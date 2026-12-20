//! The progress line on stderr while the Semantic model embeds Messages (`index --semantic`,
//! and a headless semantic search catching up): Semantic coverage, Messages done, time left.

use std::io::{self, IsTerminal, Write};
use std::time::{Duration, Instant};

use aigrep_core::{Aigrep, Error};

/// Least time between two progress lines when stderr isn't a terminal (each is a new line).
const LINE_EVERY: Duration = Duration::from_secs(1);
/// Least time between two redraws of the line on a terminal.
const REDRAW_EVERY: Duration = Duration::from_millis(100);

/// Gives every message without a vector one, reporting on stderr; silent when there is
/// nothing to embed. Returns how many messages were embedded.
pub(crate) fn embed_missing(core: &mut Aigrep) -> Result<usize, Error> {
    let total = core.semantic_status()?.map_or(0, |s| s.total);
    let start = Instant::now();
    let mut line = StatusLine::new(Some(LINE_EVERY));
    let embedded = core.embed_missing(&mut |done, todo| {
        line.show(done >= todo, || {
            describe(total, done, todo, start.elapsed())
        });
    })?;
    line.finish();
    Ok(embedded)
}

/// A throttled status line on stderr: redrawn in place on a terminal; elsewhere a new line at
/// most every `off_terminal`, or none until the caller's last word when that is `None`.
pub(crate) struct StatusLine {
    terminal: bool,
    off_terminal: Option<Duration>,
    shown: Option<Instant>,
    /// A line is drawn on the terminal without its newline.
    open: bool,
}

impl StatusLine {
    pub(crate) fn new(off_terminal: Option<Duration>) -> Self {
        StatusLine {
            terminal: io::stderr().is_terminal(),
            off_terminal,
            shown: None,
            open: false,
        }
    }

    /// Shows `text()`, unless the line was shown too recently; `last` always shows.
    pub(crate) fn show(&mut self, last: bool, text: impl FnOnce() -> String) {
        let every = match (self.terminal, self.off_terminal) {
            (true, _) => REDRAW_EVERY,
            (false, Some(every)) => every,
            (false, None) => return,
        };
        if !last && self.shown.is_some_and(|at| at.elapsed() < every) {
            return;
        }
        self.shown = Some(Instant::now());
        let text = text();
        let mut err = io::stderr().lock();
        let _ = if self.terminal {
            self.open = true;
            write!(err, "\r\x1b[2K{text}")
        } else {
            writeln!(err, "{text}")
        };
        let _ = err.flush();
    }

    /// Ends the line drawn on the terminal, keeping it.
    pub(crate) fn finish(&mut self) {
        if self.open {
            eprintln!();
            self.open = false;
        }
    }

    /// Erases the line drawn on the terminal.
    pub(crate) fn clear(&mut self) {
        if self.open {
            eprint!("\r\x1b[2K");
            self.open = false;
        }
    }
}

/// `embedding · 42% semantic coverage · 320/1000 messages · 1m 05s left`: coverage counts the
/// messages embedded before this run; it reads 100% only once every message has a vector.
pub fn describe(total: usize, done: usize, todo: usize, elapsed: Duration) -> String {
    let covered = total.saturating_sub(todo.saturating_sub(done));
    let percent = if total == 0 || covered >= total {
        100
    } else {
        (covered * 100 / total).min(99)
    };
    let tail = if done >= todo {
        format!("done in {}", duration(elapsed))
    } else if done == 0 {
        "starting".into()
    } else {
        let left = elapsed.mul_f64((todo - done) as f64 / done as f64);
        format!("{} left", duration(left))
    };
    format!("embedding · {percent}% semantic coverage · {done}/{todo} messages · {tail}")
}

/// `<1s`, `42s`, `3m 05s`, `1h 02m`.
fn duration(d: Duration) -> String {
    let s = d.as_secs();
    match s {
        0 => "<1s".into(),
        1..=59 => format!("{s}s"),
        60..=3599 => format!("{}m {:02}s", s / 60, s % 60),
        _ => format!("{}h {:02}m", s / 3600, s % 3600 / 60),
    }
}
