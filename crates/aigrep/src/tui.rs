//! The interactive terminal: raw mode, alternate screen, mouse capture, and the event loop that
//! feeds key, mouse and tick events to the [`App`].

use std::io::{self, IsTerminal};
use std::time::{Duration, Instant};

use aigrep_core::{Aigrep, Env, Indexer, LiveOptions};
use ratatui::backend::CrosstermBackend;
use ratatui::crossterm::event::{self, DisableMouseCapture, EnableMouseCapture, Event};
use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::Terminal;

use crate::app::{App, AppOptions, Control, TICK_MS};
use crate::Failure;

/// Opens the index, runs the TUI over it while a background indexer rescans and follows the
/// stores, then prints the exit summary.
pub(crate) fn run() -> Result<(), Failure> {
    let env = Env::from_process();
    let core = Aigrep::open(env.clone())?;
    let reader = core.reader()?;
    let mut app = App::new(reader, AppOptions::from_env(&env));
    app.attach(Indexer::spawn(core, LiveOptions::default()));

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
    for effect in app.exit_effects() {
        if let Err(e) = crate::effects::perform(&effect, &mut io::stdout()) {
            eprintln!("aigrep: {e}");
        }
    }
    // The cd file is a separate channel: the summary only goes to a terminal.
    if io::stdout().is_terminal() {
        println!("{}", app.summary());
    }
    Ok(())
}

fn event_loop<B: ratatui::backend::Backend + io::Write>(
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
            for effect in app.take_effects() {
                if let Err(e) = crate::effects::perform(&effect, term.backend_mut()) {
                    app.effect_failed(&effect, &e.to_string());
                }
            }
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
