//! The interactive terminal: raw mode, alternate screen, mouse capture, and the event loop that
//! feeds key, mouse and tick events to the [`App`].

use std::io::{self, IsTerminal};
use std::time::{Duration, Instant};

use aigrep_core::config::Config;
use aigrep_core::{Aigrep, Env, Error, Indexer, LiveOptions};
use ratatui::backend::CrosstermBackend;
use ratatui::crossterm::event::{self, DisableMouseCapture, EnableMouseCapture, Event};
use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::Terminal;

use crate::app::{Answer, App, AppOptions, Control, Effect, RebuildPrompt, TICK_MS};
use crate::Failure;

/// Opens the index, runs the TUI over it while a background indexer rescans and follows the
/// stores, then prints the exit summary. When opening would drop removed sessions, the launch
/// modal asks first.
pub(crate) fn run() -> Result<(), Failure> {
    let env = crate::env();
    let config = Config::read(&env);
    let launch = match Aigrep::open(env.clone()) {
        // Nobody to ask: refuse, as every command does.
        Err(Error::WouldDropRemoved(at_stake)) if io::stdin().is_terminal() => {
            let truecolor = crate::theme::truecolor_supported();
            let prompt = RebuildPrompt::new(env.clone(), at_stake, &config, truecolor);
            Launch::Ask(Box::new(prompt))
        }
        opened => Launch::Open(Box::new(app(opened?, &env, &config)?)),
    };

    // Open where we draw first: failing after raw mode would leave the shell in it.
    let mut out = terminal()?;
    enable_raw_mode()?;
    execute!(out, EnterAlternateScreen, EnableMouseCapture)?;
    let mut term = Terminal::new(CrosstermBackend::new(out))?;
    let result = session(&mut term, launch, &env, &config);
    disable_raw_mode()?;
    execute!(
        term.backend_mut(),
        DisableMouseCapture,
        LeaveAlternateScreen
    )?;
    term.show_cursor()?;
    let Some(app) = result? else {
        if io::stdout().is_terminal() {
            println!("aigrep · nothing rebuilt, the index is as it was");
        }
        return Ok(());
    };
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

/// How the TUI starts.
enum Launch {
    Open(Box<App>),
    /// The index must be rebuilt, which would drop removed sessions.
    Ask(Box<RebuildPrompt>),
}

/// The App on `core`, which a background indexer keeps up to date.
fn app(core: Aigrep, env: &Env, config: &Config) -> Result<App, Failure> {
    let mut app = App::new(core.reader()?, AppOptions::from_env(env));
    let options = LiveOptions::default().following(config.index.watch);
    app.attach(Indexer::spawn(core, options));
    Ok(app)
}

/// Runs the TUI until the user quits; `None` when they quit at the launch modal.
fn session<B: ratatui::backend::Backend + io::Write>(
    term: &mut Terminal<B>,
    launch: Launch,
    env: &Env,
    config: &Config,
) -> Result<Option<App>, Failure> {
    let mut app = match launch {
        Launch::Open(app) => *app,
        Launch::Ask(mut prompt) => loop {
            let Some(done) = ask(term, &mut prompt)? else {
                return Ok(None);
            };
            // `None`: more is at stake by now, so the modal asks again.
            if let Some(core) = prompt.open()? {
                let mut app = app(core, env, config)?;
                app.announce_rebuild(done);
                break app;
            }
        },
    };
    event_loop(term, &mut app)?;
    Ok(Some(app))
}

/// Shows the launch modal until the user decides: what to say after the rebuild, or `None` to
/// leave the index as it is.
fn ask<B: ratatui::backend::Backend>(
    term: &mut Terminal<B>,
    prompt: &mut RebuildPrompt,
) -> io::Result<Option<String>> {
    // Keys typed before the modal shows (a search, typed ahead) are no answer to it.
    while event::poll(Duration::ZERO)? {
        event::read()?;
    }
    let tick = Duration::from_millis(TICK_MS);
    let mut last = Instant::now();
    loop {
        term.draw(|f| prompt.draw(f))?;
        let mut answer = Answer::Wait;
        if event::poll(tick.saturating_sub(last.elapsed()))? {
            answer = match event::read()? {
                Event::Key(k) => prompt.key(k),
                Event::Mouse(m) => prompt.mouse(m),
                _ => Answer::Wait,
            };
        }
        if answer == Answer::Wait && last.elapsed() >= tick {
            answer = prompt.tick();
            last = Instant::now();
        }
        match answer {
            Answer::Wait => {}
            Answer::Quit => return Ok(None),
            Answer::Rebuild(done) => return Ok(Some(done)),
        }
    }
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
