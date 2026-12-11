//! The interactive terminal: raw mode, alternate screen, mouse capture, and the event loop that
//! feeds key, mouse and tick events to the [`App`].

use std::io;
use std::time::{Duration, Instant};

use aigrep_core::{Aigrep, Env};
use ratatui::backend::CrosstermBackend;
use ratatui::crossterm::event::{self, DisableMouseCapture, EnableMouseCapture, Event};
use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::Terminal;

use crate::app::{App, AppOptions, Control, TICK_MS};
use crate::Failure;

/// Opens the index, rescans, runs the TUI, then prints the exit summary.
pub(crate) fn run() -> Result<(), Failure> {
    let env = Env::from_process();
    let mut core = Aigrep::open(env.clone())?;
    // Live, background indexing comes with the splash (ticket 08).
    core.rescan(&mut |_| {})?;
    let mut app = App::new(core, AppOptions::from_env(&env));

    enable_raw_mode()?;
    let mut out = io::stdout();
    execute!(out, EnterAlternateScreen, EnableMouseCapture)?;
    let mut term = Terminal::new(CrosstermBackend::new(out))?;
    let result = event_loop(&mut term, &mut app);
    disable_raw_mode()?;
    execute!(
        term.backend_mut(),
        DisableMouseCapture,
        LeaveAlternateScreen
    )?;
    term.show_cursor()?;
    result?;
    println!("{}", app.summary());
    Ok(())
}

fn event_loop<B: ratatui::backend::Backend>(
    term: &mut Terminal<B>,
    app: &mut App,
) -> io::Result<()> {
    let tick = Duration::from_millis(TICK_MS);
    let mut last = Instant::now();
    loop {
        term.draw(|f| app.draw(f))?;
        let wait = tick.saturating_sub(last.elapsed());
        if event::poll(wait)? {
            let control = match event::read()? {
                Event::Key(k) => app.key(k),
                Event::Mouse(m) => app.mouse(m),
                _ => Control::Continue,
            };
            if control == Control::Quit {
                return Ok(());
            }
        }
        if last.elapsed() >= tick {
            app.tick();
            last = Instant::now();
        }
    }
}
