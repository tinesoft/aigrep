//! The interactive terminal: raw mode, alternate screen, mouse capture, and the event loop that
//! feeds key, mouse and tick events to the [`App`].

use std::io::{self, IsTerminal};
use std::time::{Duration, Instant};

use aigrep_core::config::Config;
use aigrep_core::{Aigrep, Indexer, LiveOptions};
use ratatui::backend::CrosstermBackend;
use ratatui::crossterm::event::{self, DisableMouseCapture, EnableMouseCapture, Event};
use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::Terminal;

use crate::app::{App, AppOptions, Control, Effect, TICK_MS};
use crate::Failure;

/// Opens the index, runs the TUI over it while a background indexer rescans and follows the
/// stores, then prints the exit summary.
pub(crate) fn run() -> Result<(), Failure> {
    let env = crate::env();
    let index = Config::read(&env).index;
    let core = Aigrep::open(env.clone())?;
    let reader = core.reader()?;
    let mut app = App::new(reader, AppOptions::from_env(&env));
    app.attach(Indexer::spawn(
        core,
        LiveOptions::default().following(index.watch),
    ));

    // Open where we draw first: failing after raw mode would leave the shell in it.
    let mut out = terminal()?;
    enable_raw_mode()?;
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
    let (resume, effects): (Vec<_>, Vec<_>) = app
        .exit_effects()
        .into_iter()
        .partition(|e| matches!(e, Effect::Resume { .. }));
    for effect in effects {
        if let Err(e) = crate::effects::perform(&effect, &mut io::stdout()) {
            eprintln!("aigrep: {e}");
        }
    }
    // The cd file is a separate channel: the summary only goes to a terminal. On resume it is
    // the `resuming …` line, printed just before the exec. A printed path is stdout's only line.
    if io::stdout().is_terminal() && !app.printing() {
        println!("{}", app.summary());
    }
    for effect in resume {
        if let Err(e) = crate::effects::perform(&effect, &mut io::stdout()) {
            eprintln!("aigrep: couldn't resume · {e}");
            std::process::exit(1);
        }
    }
    Ok(())
}

/// Where the TUI draws: stdout, or the controlling terminal when stdout is captured
/// (`cd "$(aigrep)"` with "enter does: print path"), so stdout holds only the printed path.
fn terminal() -> io::Result<Box<dyn io::Write>> {
    if io::stdout().is_terminal() {
        return Ok(Box::new(io::stdout()));
    }
    let tty = if cfg!(windows) { "CONOUT$" } else { "/dev/tty" };
    Ok(Box::new(std::fs::OpenOptions::new().write(true).open(tty)?))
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
                let done = if matches!(effect, Effect::OpenEditor { gui: false, .. }) {
                    suspended(term, || crate::effects::perform(&effect, &mut io::sink()))
                } else {
                    crate::effects::perform(&effect, term.backend_mut())
                };
                if let Err(e) = done {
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

/// Runs `f` with the terminal handed back (a terminal editor): leaves the alternate screen and
/// raw mode, then restores both and redraws everything.
fn suspended<B: ratatui::backend::Backend + io::Write>(
    term: &mut Terminal<B>,
    f: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    disable_raw_mode()?;
    execute!(
        term.backend_mut(),
        DisableMouseCapture,
        LeaveAlternateScreen
    )?;
    term.show_cursor()?;
    let result = f();
    enable_raw_mode()?;
    execute!(term.backend_mut(), EnterAlternateScreen, EnableMouseCapture)?;
    term.clear()?;
    result
}
