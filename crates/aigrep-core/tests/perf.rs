//! Seam 1: the performance budgets, on a generated 5k-session corpus (`common/synth.rs`).
//!
//! - every search finishes under 50 ms;
//! - a warm start (opening an existing index and reading what the start screen shows) under
//!   150 ms;
//! - redaction throughput during indexing is measured and reported, with a floor;
//! - every semantic search, query embedding included, finishes under 200 ms (ADR 0005), and the
//!   first run's embedding throughput is reported. It uses the real Semantic model when
//!   `AIGREP_SEMANTIC_MODEL` names its file (a tar or a folder). Without it (CI), the tiny test
//!   model embeds the Queries and every message gets a 384-wide vector made from a hash of its
//!   text, so the scan reads as many bytes as with the real model, in seconds instead of the
//!   minutes a model takes to embed the corpus.
//!
//! Timings only mean something in an optimised build, so this runs with
//! `cargo test --release -p aigrep-core --test perf -- --nocapture` (a CI step does). Slow
//! runners multiply every budget by `AIGREP_PERF_TOLERANCE` (default 1). To iterate on a
//! budget, set `AIGREP_PERF_DIR` to a folder: the corpus and its index are kept there and reused.

mod common;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use aigrep_core::semantic::Vectorizer;
use aigrep_core::{Aigrep, Env, Grouping, MatchMode, Query, Sort};
use chrono::{TimeZone, Utc};
use common::synth;
use common::Fixture;

const SEARCH_BUDGET: Duration = Duration::from_millis(50);
/// A TUI semantic search runs on Enter, so it gets more (ADR 0005).
const SEMANTIC_BUDGET: Duration = Duration::from_millis(200);
const STARTUP_BUDGET: Duration = Duration::from_millis(150);
/// Redaction must not be what makes indexing slow: MB of message text per second of
/// `redact` time.
const REDACTION_FLOOR_MB_S: f64 = 20.0;

fn tolerance() -> f64 {
    std::env::var("AIGREP_PERF_TOLERANCE")
        .ok()
        .and_then(|v| v.parse().ok())
        .filter(|t: &f64| *t >= 1.0)
        .unwrap_or(1.0)
}

/// The median of `runs` timings of `f`, after one warm-up run.
fn median(runs: usize, mut f: impl FnMut()) -> Duration {
    f();
    let mut times: Vec<Duration> = (0..runs)
        .map(|_| {
            let at = Instant::now();
            f();
            at.elapsed()
        })
        .collect();
    times.sort();
    times[runs / 2]
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

/// Queries a user types, from the rarest to the most common, in every mode and shape. The
/// corpus's word frequencies follow Zipf's law: `the` is in nearly every message, `file` and
/// `error` in many, domain words like `deadlock` in few.
fn queries() -> Vec<(&'static str, Query)> {
    let q = |text: &str, mode| Query::new(text, mode);
    vec![
        ("rare id", Query::literal(synth::ticket(4242))),
        ("domain word", Query::literal("deadlock")),
        ("common word", Query::literal("error")),
        ("stopword", Query::literal("the")),
        ("two words", Query::literal("rate limit")),
        ("two stopwords", Query::literal("the and")),
        ("phrase", Query::literal("\"in the\"")),
        ("exclusion", Query::literal("error -file")),
        ("2 chars", Query::literal("ui")),
        ("1 char", Query::literal("x")),
        ("short + long", Query::literal("ui error")),
        (
            "facets",
            Query::literal("harness:cla project:project-0 after:90d file"),
        ),
        ("role facet", Query::literal("role:user error")),
        (
            "newest by day",
            Query::literal("file")
                .with_sort(Sort::Newest)
                .with_grouping(Grouping::Day),
        ),
        ("regex", q(r"error:? \w+", MatchMode::Regex)),
        ("regex, common", q(r"the \w+ing", MatchMode::Regex)),
        ("regex, no literal", q(r"deadlock|panic", MatchMode::Regex)),
        ("fuzzy", q("dedlok", MatchMode::Fuzzy)),
        ("fuzzy, 2 atoms", q("ratelim retr", MatchMode::Fuzzy)),
    ]
}

/// Semantic Queries, with and without facets and `-term`s.
fn semantic_queries() -> Vec<(&'static str, Query)> {
    let q = |text: &str| Query::new(text, MatchMode::Semantic);
    vec![
        (
            "sentence",
            q("why does the client keep failing with a rate limit error"),
        ),
        ("one word", q("deadlock")),
        ("rare id", q(&synth::ticket(4242))),
        (
            "facets",
            q("harness:cla role:user after:90d retry with backoff"),
        ),
        ("exclusion", q("connection refused -timeout")),
    ]
}

/// The Semantic model the semantic case runs on: `AIGREP_SEMANTIC_MODEL`, else the tiny one.
fn semantic_model() -> (PathBuf, bool) {
    match std::env::var_os("AIGREP_SEMANTIC_MODEL") {
        Some(path) => (PathBuf::from(path), true),
        None => (
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/semantic/tiny"),
            false,
        ),
    }
}

/// Stands in for the real model when embedding the corpus: a unit vector of the real model's
/// width, from a hash of the text.
struct Hashed(String);

impl Vectorizer for Hashed {
    fn id(&self) -> &str {
        &self.0
    }

    fn embed(&self, texts: &[&str]) -> aigrep_core::Result<Vec<Vec<f32>>> {
        Ok(texts
            .iter()
            .map(|text| {
                let mut x = text.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
                    (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
                }) | 1;
                let v: Vec<f32> = (0..384)
                    .map(|_| {
                        x ^= x << 13;
                        x ^= x >> 7;
                        x ^= x << 17;
                        (x >> 40) as f32 / (1u64 << 24) as f32 - 0.5
                    })
                    .collect();
                let norm = v.iter().map(|a| a * a).sum::<f32>().sqrt();
                v.into_iter().map(|a| a / norm).collect()
            })
            .collect())
    }
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "timings need an optimised build: cargo test --release --test perf"
)]
fn the_5k_session_corpus_meets_the_budgets() {
    let tolerance = tolerance();
    let fx = Fixture::empty();
    let (home, index) = match std::env::var_os("AIGREP_PERF_DIR") {
        Some(dir) => (
            PathBuf::from(&dir).join("home"),
            PathBuf::from(&dir).join("index"),
        ),
        None => (
            fx.home.path().to_path_buf(),
            fx.aigrep_home.path().to_path_buf(),
        ),
    };
    let env = Env::new(
        home.clone(),
        home.join(".local/share"),
        [("AIGREP_HOME".to_string(), index.display().to_string())],
    );
    let at = Instant::now();
    let fresh = !home.join(".claude").exists();
    let corpus = if fresh {
        synth::generate(&home)
    } else {
        synth::Corpus::default()
    };
    eprintln!(
        "generated {} sessions · {} messages · {:.1} MB text · {:.1} MB files in {:.1}s",
        corpus.sessions,
        corpus.messages,
        corpus.text_bytes as f64 / 1e6,
        corpus.file_bytes as f64 / 1e6,
        at.elapsed().as_secs_f64()
    );

    // Indexing (a first run) and redaction throughput.
    let at = Instant::now();
    let mut core = Aigrep::open(env.clone()).unwrap();
    let summary = core.rescan(&mut |_| {}).unwrap();
    let indexing = at.elapsed();
    let throughput = summary.redaction_throughput();
    eprintln!(
        "indexed {} sessions in {:.1}s · redaction {:.1} MB in {:.0} ms = {:.0} MB/s",
        summary.sessions_written,
        indexing.as_secs_f64(),
        summary.redacted_bytes as f64 / 1e6,
        ms(summary.redaction_time),
        throughput
    );
    if fresh {
        assert_eq!(summary.sessions_written, synth::SESSIONS);
        assert!(summary.redacted_bytes as usize >= corpus.text_bytes / 2);
    }
    assert!(fresh || summary.sessions_written == 0 || throughput > 0.0);
    assert!(
        !fresh || throughput * tolerance >= REDACTION_FLOOR_MB_S,
        "redaction {throughput:.1} MB/s is under {REDACTION_FLOOR_MB_S} MB/s"
    );
    let index_path = core.index_path().to_path_buf();
    drop(core);

    // Warm startup: open the existing index, open the reader the TUI keeps, read the stats and
    // sources the start screen shows. The rescan runs in the background, so it isn't counted.
    let startup = median(5, || {
        let core = Aigrep::open(env.clone()).unwrap();
        let reader = core.reader().unwrap();
        let stats = reader.stats().unwrap();
        assert_eq!(stats.sessions, synth::SESSIONS);
        reader.sources().unwrap();
    });
    eprintln!(
        "warm startup {:.1} ms (budget {:.0} ms) · index {:.1} MB",
        ms(startup),
        ms(STARTUP_BUDGET) * tolerance,
        std::fs::metadata(&index_path).unwrap().len() as f64 / 1e6
    );

    // Searches.
    let core = Aigrep::open(env.clone()).unwrap();
    let now = Utc.with_ymd_and_hms(2026, 12, 10, 12, 0, 0).unwrap();
    let mut over = vec![];
    for (name, query) in queries() {
        let mut hits = 0;
        let time = median(5, || {
            hits = core.search_at(&query, now).unwrap().hit_count;
        });
        eprintln!("search {name:>17} {:7.1} ms · {hits} hits", ms(time));
        assert!(hits > 0, "{name} found nothing");
        if time.as_secs_f64() > SEARCH_BUDGET.as_secs_f64() * tolerance {
            over.push(format!("{name} {:.1} ms", ms(time)));
        }
    }
    let rare = core
        .search_at(&Query::literal(synth::ticket(4242)), now)
        .unwrap();
    assert_eq!(rare.session_count, 1);

    assert!(
        startup.as_secs_f64() <= STARTUP_BUDGET.as_secs_f64() * tolerance,
        "warm startup {:.1} ms is over budget",
        ms(startup)
    );
    assert!(over.is_empty(), "searches over the 50 ms budget: {over:?}");

    // Semantic: the first run embeds every user and agent message, then searches.
    let mut core = Aigrep::open(env.clone()).unwrap();
    let (model, real) = semantic_model();
    let id = core.install_semantic_model(&model).unwrap().id;
    let at = Instant::now();
    let embedded = if real {
        core.embed_missing(&mut |_, _| {}).unwrap()
    } else {
        core.embed_missing_with(&Hashed(id.clone()), &mut |_, _| {})
            .unwrap()
    };
    let embedding = at.elapsed();
    let status = core.semantic_status().unwrap().unwrap();
    assert_eq!(status.coverage(), 1.0);
    eprintln!(
        "semantic model {id}{} · embedded {embedded} messages in {:.1}s = {:.0} messages/s on {} \
         threads · {:.1} MB with vectors",
        if real {
            ""
        } else {
            " (tiny, with hashed vectors)"
        },
        embedding.as_secs_f64(),
        embedded as f64 / embedding.as_secs_f64(),
        std::thread::available_parallelism().map_or(1, |n| n.get()),
        status.bytes as f64 / 1e6
    );
    let core = Aigrep::open(env.clone()).unwrap();
    let mut over = vec![];
    // The model keeps the last Query's vector, so the Queries take turns: each timed search
    // embeds its Query, as a new Query typed in the TUI does. The first round warms up.
    let queries = semantic_queries();
    let mut times = vec![vec![]; queries.len()];
    let mut hits = vec![0; queries.len()];
    for round in 0..6 {
        for (i, (_, query)) in queries.iter().enumerate() {
            let at = Instant::now();
            hits[i] = core.search_at(query, now).unwrap().hit_count;
            if round > 0 {
                times[i].push(at.elapsed());
            }
        }
    }
    for (i, (name, _)) in queries.iter().enumerate() {
        times[i].sort();
        let time = times[i][times[i].len() / 2];
        eprintln!("semantic {name:>15} {:7.1} ms · {} hits", ms(time), hits[i]);
        // The real model's threshold may keep nothing of the synthetic word salad; the tiny
        // model has none, so every search there has Hits to rank.
        assert!(real || hits[i] > 0, "{name} found nothing");
        if time.as_secs_f64() > SEMANTIC_BUDGET.as_secs_f64() * tolerance {
            over.push(format!("{name} {:.1} ms", ms(time)));
        }
    }
    assert!(
        over.is_empty(),
        "semantic searches over the 200 ms budget: {over:?}"
    );
}
