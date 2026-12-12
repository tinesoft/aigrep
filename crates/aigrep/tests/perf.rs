//! Seam 2: the performance budgets as the TUI meets them, on the generated 5k-session corpus.
//!
//! - warm startup: open an existing index, open the reader, build the `App` and draw its first
//!   frame (132×40) under 150 ms;
//! - typing a query: each keystroke, with its search and the frame drawn after it, under 50 ms.
//!
//! Like `aigrep-core/tests/perf.rs`, it needs an optimised build
//! (`cargo test --release -p aigrep --test perf -- --nocapture`), honours
//! `AIGREP_PERF_TOLERANCE` and `AIGREP_PERF_DIR`.

#[path = "../../aigrep-core/tests/common/synth.rs"]
mod synth;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use aigrep::app::{App, AppOptions, HookEnv};
use aigrep_core::{Aigrep, Env};
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Terminal;
use tempfile::TempDir;

const KEYSTROKE_BUDGET: Duration = Duration::from_millis(50);
const STARTUP_BUDGET: Duration = Duration::from_millis(150);

fn tolerance() -> f64 {
    std::env::var("AIGREP_PERF_TOLERANCE")
        .ok()
        .and_then(|v| v.parse().ok())
        .filter(|t: &f64| *t >= 1.0)
        .unwrap_or(1.0)
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

fn app(env: &Env) -> App {
    let core = Aigrep::open(env.clone()).unwrap();
    let options = AppOptions {
        truecolor: true,
        project_exists: Box::new(|_: &Path| true),
        hook: HookEnv::detect(env, aigrep_core::hook::Platform::Linux),
        ..AppOptions::from_env(env)
    };
    // The TUI reads through a second connection; the indexer thread it then spawns (a thread
    // start, rescanning in the background) isn't part of the budget.
    App::new(core.reader().unwrap(), options)
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "timings need an optimised build: cargo test --release --test perf"
)]
fn warm_startup_and_typing_meet_the_budgets() {
    let tolerance = tolerance();
    let tmp = TempDir::new().unwrap();
    let dir = std::env::var_os("AIGREP_PERF_DIR").map_or(tmp.path().to_path_buf(), PathBuf::from);
    let (home, index) = (dir.join("home"), dir.join("index"));
    if !home.join(".claude").exists() {
        synth::generate(&home);
    }
    let env = Env::new(
        home.clone(),
        home.join(".local/share"),
        [("AIGREP_HOME".to_string(), index.display().to_string())],
    );
    Aigrep::open(env.clone())
        .unwrap()
        .rescan(&mut |_| {})
        .unwrap();

    let mut term = Terminal::new(TestBackend::new(132, 40)).unwrap();
    let mut startups: Vec<Duration> = (0..6)
        .map(|_| {
            let at = Instant::now();
            let mut app = app(&env);
            term.draw(|f| app.draw(f)).unwrap();
            at.elapsed()
        })
        .skip(1)
        .collect();
    startups.sort();
    let startup = startups[startups.len() / 2];
    eprintln!("warm startup to first frame {:.1} ms", ms(startup));

    // Each keystroke's median over 3 typing runs, each in a fresh App: one cold or noisy
    // run doesn't fail the budget.
    const TYPED: &str = "error the deadlock";
    let runs: Vec<(Vec<Duration>, Duration)> = (0..3)
        .map(|_| {
            let mut app = app(&env);
            term.draw(|f| app.draw(f)).unwrap();
            let keys = TYPED
                .chars()
                .map(|c| {
                    let at = Instant::now();
                    app.key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
                    term.draw(|f| app.draw(f)).unwrap();
                    at.elapsed()
                })
                .collect();
            let at = Instant::now();
            app.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
            term.draw(|f| app.draw(f)).unwrap();
            (keys, at.elapsed())
        })
        .collect();
    let median = |mut v: Vec<Duration>| {
        v.sort();
        v[v.len() / 2]
    };
    let mut slowest = (Duration::ZERO, String::new());
    for i in 0..TYPED.len() {
        let took = median(runs.iter().map(|(keys, _)| keys[i]).collect());
        if took > slowest.0 {
            slowest = (took, TYPED[..=i].to_string());
        }
    }
    let enter = median(runs.iter().map(|(_, enter)| *enter).collect());
    eprintln!(
        "slowest keystroke {:.1} ms (after `{}`) · enter {:.1} ms",
        ms(slowest.0),
        slowest.1,
        ms(enter)
    );

    assert!(
        startup.as_secs_f64() <= STARTUP_BUDGET.as_secs_f64() * tolerance,
        "warm startup {:.1} ms is over budget",
        ms(startup)
    );
    for (what, took) in [("keystroke", slowest.0), ("enter", enter)] {
        assert!(
            took.as_secs_f64() <= KEYSTROKE_BUDGET.as_secs_f64() * tolerance,
            "{what} took {:.1} ms",
            ms(took)
        );
    }
}
