//! Seam 2: the performance budgets as the TUI meets them, on the generated 5k-session corpus.
//!
//! - warm startup: open an existing index, open the reader, build the `App` and draw its first
//!   frame (132×40) under 150 ms;
//! - typing a query: each keystroke, with its search and the frame drawn after it, under 50 ms,
//!   also while the live indexer embeds Messages in the background (ADR 0005).
//!
//! Like `aigrep-core/tests/perf.rs`, it needs an optimised build
//! (`cargo test --release -p aigrep --test perf -- --nocapture`), honours
//! `AIGREP_PERF_TOLERANCE` and `AIGREP_PERF_DIR`.

#[path = "../../aigrep-core/tests/common/synth.rs"]
mod synth;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use aigrep::app::{App, AppOptions, HookEnv};
use aigrep_core::{Aigrep, Env, Indexer, LiveOptions};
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

    let (slowest, enter) = typing(&env, &mut term);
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

/// The slowest keystroke of typing a query (with the query so far) and the Enter after it:
/// each keystroke's median over 3 typing runs, each in a fresh App, so one cold or noisy run
/// doesn't fail the budget.
fn typing(env: &Env, term: &mut Terminal<TestBackend>) -> ((Duration, String), Duration) {
    const TYPED: &str = "error the deadlock";
    let runs: Vec<(Vec<Duration>, Duration)> = (0..3)
        .map(|_| {
            let mut app = app(env);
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
    (slowest, enter)
}

/// The Semantic model to embed with: `AIGREP_SEMANTIC_MODEL` (a tar or folder), else the
/// core's tiny test model.
fn semantic_model() -> PathBuf {
    std::env::var_os("AIGREP_SEMANTIC_MODEL").map_or_else(
        || {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../aigrep-core/tests/fixtures/semantic/tiny")
        },
        PathBuf::from,
    )
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "timings need an optimised build: cargo test --release --test perf"
)]
fn typing_meets_its_budget_while_messages_are_embedded_in_the_background() {
    let tolerance = tolerance();
    let tmp = TempDir::new().unwrap();
    let dir = std::env::var_os("AIGREP_PERF_DIR").map_or(tmp.path().to_path_buf(), PathBuf::from);
    // A fresh index of its own, so every run has Messages to embed.
    let (home, index) = (dir.join("home"), tmp.path().join("index-semantic"));
    if !home.join(".claude").exists() {
        synth::generate(&home);
    }
    let env = Env::new(
        home.clone(),
        home.join(".local/share"),
        [("AIGREP_HOME".to_string(), index.display().to_string())],
    );
    let mut core = Aigrep::open(env.clone()).unwrap();
    core.rescan(&mut |_| {}).unwrap();
    core.install_semantic_model(&semantic_model()).unwrap();
    let indexer = Indexer::spawn(core, LiveOptions::manual());
    // Wait for the first batch: embedding is under way.
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        match indexer.try_recv() {
            Some(aigrep_core::IndexEvent::Embedded { .. }) => break,
            Some(_) => {}
            None if Instant::now() > deadline => panic!("background embedding never started"),
            None => std::thread::sleep(Duration::from_millis(5)),
        }
    }

    let mut term = Terminal::new(TestBackend::new(132, 40)).unwrap();
    let (slowest, enter) = typing(&env, &mut term);
    let still = std::iter::from_fn(|| indexer.try_recv())
        .filter(|e| matches!(e, aigrep_core::IndexEvent::Embedded { .. }))
        .count();
    eprintln!(
        "while embedding ({still} batches meanwhile): slowest keystroke {:.1} ms (after `{}`) · \
         enter {:.1} ms",
        ms(slowest.0),
        slowest.1,
        ms(enter)
    );
    for (what, took) in [("keystroke", slowest.0), ("enter", enter)] {
        assert!(
            took.as_secs_f64() <= KEYSTROKE_BUDGET.as_secs_f64() * tolerance,
            "{what} took {:.1} ms while embedding",
            ms(took)
        );
    }
}
