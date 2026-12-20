//! The semantic eval set: hand-written Queries over the fixture corpus (every harness fixture),
//! each paired with the Session(s) it means, worded to share few words with them. It runs
//! against a real Semantic model, so it is opt-in:
//!
//! ```sh
//! AIGREP_SEMANTIC_EVAL=<model tar or folder> cargo test -p aigrep-core --test semantic_eval -- --nocapture
//! ```
//!
//! Without `AIGREP_SEMANTIC_EVAL` every test here passes without doing anything. With it, the
//! model's built-in ranking (threshold, [`aigrep_core::semantic::RRF_K`]) must keep the
//! recall below; `AIGREP_SEMANTIC_EVAL_SWEEP=1` (or a list of thresholds, `=0.8,0.85`) also prints
//! where the expected Sessions and nonsense Queries sit by similarity, and a sweep of thresholds
//! and fusion constants: how they were tuned.

mod common;

use std::path::PathBuf;

use aigrep_core::semantic::Ranking;
use aigrep_core::{Aigrep, Grouping, MatchMode, Query, Search};
use chrono::{TimeZone, Utc};
use common::Fixture;

/// A Query and the Sessions (harness code, id) that answer it; any of them counts. Aider's
/// session ids start with a hash of the fixture's path, so they are matched by their end.
const CASES: &[(&str, &[(&str, &str)])] = &[
    (
        "the price is wrong by a penny after applying a discount",
        &[("aid", "20261102T091500-2")],
    ),
    (
        "the HTTP client gives up waiting for a reply",
        &[("cln", "1764500000000")],
    ),
    (
        "store compiled artifacts so we don't redo the work",
        &[("cln", "1764502400000_ab12c")],
    ),
    (
        "attach a correlation identifier to every log line",
        &[("cln", "1764500600000")],
    ),
    (
        "a test fails now and then because of the payment stub",
        &[
            ("cpv", "11111111-aaaa-4aaa-8aaa-000000000001"),
            ("opc", "ses_E"),
        ],
    ),
    (
        "where do we set how often callbacks are attempted again",
        &[
            ("cpv", "11111111-aaaa-4aaa-8aaa-000000000002"),
            ("opc", "ses_F"),
            ("cpc", "c0a1b2c3-0000-4000-8000-00000000000a"),
        ],
    ),
    (
        "sign-in test is unreliable",
        &[("kir", "k3000000-0000-4000-8000-000000000001")],
    ),
    (
        "night theme for the preferences screen",
        &[("kir", "f00dfeed0001")],
    ),
    (
        "a scheduled task executes two times",
        &[
            ("kir", "d2000000-0000-4000-8000-000000000003"),
            ("cpc", "c0a1b2c3-0000-4000-8000-00000000000d"),
        ],
    ),
    (
        "upgrade the javascript runtime in continuous integration",
        &[("kir", "c2000000-0000-4000-8000-000000000002")],
    ),
    (
        "what does the nightly archive job do",
        &[("kir", "e1000000-0000-4000-8000-000000000004")],
    ),
    (
        "bills shift by one hundredth after summing",
        &[
            ("cdx", "0193a1b2-c3d4-7e5f-8a9b-00000000000a"),
            ("cdx", "0193a1b2-c3d4-7e5f-8a9b-00000000000c"),
            ("dvn", "brisk-otter"),
            ("kil", "1764400000000"),
        ],
    ),
    (
        "pending saves get lost when the device has no network",
        &[("cur", "c0000000-0000-4000-8000-000000000001")],
    ),
    (
        "print more detail with a command line option",
        &[("cur", "c1100000-0000-4000-8000-000000000001")],
    ),
    (
        "split the list of purchases into pages",
        &[("cur", "c0000000-0000-4000-8000-000000000003")],
    ),
    (
        "the shop's payment page takes forever to load",
        &[("opc", "ses_A"), ("aid", "20261105T143012")],
    ),
    (
        "the final page of results never shows up",
        &[("gse", "20251101_1")],
    ),
    (
        "write the changelog for the next major version",
        &[("gse", "20250320_101500")],
    ),
    (
        "too many requests errors from the backend",
        &[
            ("cla", "11111111-1111-4111-8111-111111111111"),
            ("cln", "1764503000000_cd34e"),
            ("cla", "agent-a1b2c3"),
        ],
    ),
    (
        "a leaked github credential needs revoking",
        &[("cla", "55555555-5555-4555-8555-555555555555")],
    ),
    (
        "map imagery is fetched again at a different magnification",
        &[("agy", "0a9e1c2d-0000-4000-8000-00000000000a")],
    ),
    (
        "the address lookup service should try again when it fails",
        &[("agy", "0a9e1c2d-0000-4000-8000-00000000000b")],
    ),
    (
        "the text splitter's vocabulary is reloaded at every launch",
        &[("vib", "0193b2c3-d4e5-7f60-8a9b-00000000000a")],
    ),
    (
        "HMAC verification of incoming callbacks keeps failing",
        &[("fdr", "f0000000-0000-4000-8000-00000000000a")],
    ),
    (
        "the live connection retry loop burns CPU",
        &[("zed", "11111111-aaaa-4aaa-8aaa-111111111111")],
    ),
    (
        "the tax field is missing from the exported spreadsheet",
        &[("cnt", "c0000000-0000-4000-8000-00000000000a")],
    ),
    (
        "linking fails with the Microsoft compiler on Windows",
        &[("cnt", "c0000000-0000-4000-8000-00000000000b")],
    ),
    (
        "URL-friendly names lose accented characters",
        &[("grk", "01938a7e-0000-7000-8000-00000000000a")],
    ),
    (
        "string parsing breaks on escaped quotation marks",
        &[("qwn", "a0a0a0a0-0000-4000-8000-000000000001")],
    ),
    (
        "generate bills as printable documents",
        &[("kil", "ses_K1")],
    ),
    (
        "a functional programming abstraction, explained in short",
        &[("zed", "44444444-dddd-4ddd-8ddd-444444444444")],
    ),
    (
        "move periodic jobs from crontab to the init system",
        &[("cpc", "c0a1b2c3-0000-4000-8000-00000000000d")],
    ),
    // Exact identifiers (user story 12): the words decide, meaning must not bury them.
    ("keepalive", &[("cln", "1764500000000")]),
    (
        "advapi32",
        &[("cnt", "c0000000-0000-4000-8000-00000000000b")],
    ),
    ("pdfkit", &[("kil", "ses_K1")]),
    ("Retry-After", &[("cla", "agent-a1b2c3")]),
    ("load_cfg", &[("gse", "20251101_2")]),
    (
        "webhooks.toml",
        &[("cpv", "11111111-aaaa-4aaa-8aaa-000000000002")],
    ),
    ("test_coupon_rounding", &[("aid", "20261107T180000")]),
    ("middleware.ts", &[("kir", "exec-sub-1")]),
    (
        "contraction hierarchies",
        &[("agy", "0a9e1c2d-0000-4000-8000-00000000000d")],
    ),
    (
        "slugify unicode",
        &[("grk", "01938a7e-0000-7000-8000-00000000000a")],
    ),
];

/// Queries nothing in the corpus is about: they should find (next to) nothing.
const NONSENSE: &[&str] = &[
    "a recipe for banana bread",
    "who won the football world cup",
    "knitting pattern for a wool sweater",
    "best hiking trails in the alps",
    "how to tune a guitar",
    "symptoms of the common cold",
];

/// The guards the built-in ranking must keep on this set.
const MIN_RECALL_AT_3: f64 = 0.8;
const MIN_MRR: f64 = 0.7;
/// Hits a nonsense Query returns on average, at most.
const MAX_NONSENSE_HITS: f64 = 2.0;

/// The eval model, when the eval is asked for.
fn eval_model() -> Option<PathBuf> {
    std::env::var_os("AIGREP_SEMANTIC_EVAL").map(PathBuf::from)
}

/// The fixture corpus indexed and embedded with `model`.
fn corpus(model: &std::path::Path) -> (Fixture, Aigrep) {
    let fx = Fixture::all();
    let mut core = Aigrep::open(fx.env()).unwrap();
    core.rescan(&mut |_| {}).unwrap();
    core.install_semantic_model(model).unwrap();
    core.embed_missing(&mut |_, _| {}).unwrap();
    (fx, core)
}

/// Far past every fixture, so recency weighs every Session the same: the eval measures the
/// ranking by meaning and words, not the fixtures' dates.
fn now() -> chrono::DateTime<Utc> {
    Utc.with_ymd_and_hms(2040, 1, 1, 0, 0, 0).unwrap()
}

fn search(core: &Aigrep, text: &str, ranking: Ranking) -> Search {
    let query = Query::new(text, MatchMode::Semantic)
        .with_max_hits(None)
        .with_grouping(Grouping::None);
    core.search_ranked(&query, ranking, now()).unwrap()
}

/// The 1-based rank of the first Session in `expected`, if any is found.
fn rank_of(results: &Search, expected: &[(&str, &str)]) -> Option<usize> {
    results
        .groups
        .iter()
        .flat_map(|g| &g.sessions)
        .position(|s| is_expected(&s.session, expected))
        .map(|at| at + 1)
}

fn is_expected(session: &aigrep_core::SessionSummary, expected: &[(&str, &str)]) -> bool {
    let key = &session.key;
    expected.iter().any(|(h, id)| {
        key.harness.code() == *h
            && (key.id == *id || (*h == "aid" && key.id.ends_with(&format!("-{id}"))))
    })
}

/// How a ranking does on the set.
#[derive(Debug, Default)]
struct Score {
    recall_at_1: f64,
    recall_at_3: f64,
    mrr: f64,
    nonsense_hits: f64,
    /// Queries whose Session is not in the first 3.
    misses: Vec<&'static str>,
}

/// Scores every ranking in `rankings` on the set, one Query at a time (the model keeps the
/// last Query's vector, so each Query is embedded once).
fn scores(core: &Aigrep, rankings: &[Ranking]) -> Vec<Score> {
    let mut out: Vec<Score> = rankings.iter().map(|_| Score::default()).collect();
    let n = CASES.len() as f64;
    for (text, expected) in CASES {
        for (ranking, score) in rankings.iter().zip(&mut out) {
            let rank = rank_of(&search(core, text, *ranking), expected);
            if let Some(rank) = rank {
                score.recall_at_1 += f64::from(u8::from(rank == 1)) / n;
                score.recall_at_3 += f64::from(u8::from(rank <= 3)) / n;
                score.mrr += 1.0 / rank as f64 / n;
            }
            if rank.is_none_or(|r| r > 3) {
                score.misses.push(text);
            }
        }
    }
    for text in NONSENSE {
        for (ranking, score) in rankings.iter().zip(&mut out) {
            score.nonsense_hits +=
                search(core, text, *ranking).hit_count as f64 / NONSENSE.len() as f64;
        }
    }
    out
}

/// The highest similarity of any Hit, or of a Hit in `expected`.
fn best_similarity(results: &Search, expected: Option<&[(&str, &str)]>) -> f32 {
    results
        .groups
        .iter()
        .flat_map(|g| &g.sessions)
        .filter(|s| expected.is_none_or(|e| is_expected(&s.session, e)))
        .flat_map(|s| &s.hits)
        .filter_map(|h| h.hit.similarity)
        .fold(0.0, f32::max)
}

#[test]
fn the_built_in_ranking_finds_the_session_each_query_means() {
    let Some(model) = eval_model() else {
        eprintln!("skipped: set AIGREP_SEMANTIC_EVAL=<model> to run the semantic eval");
        return;
    };
    let (fx, core) = corpus(&model);
    let manifest = aigrep_core::semantic::installed(&fx.env())
        .unwrap()
        .unwrap();
    let ranking = manifest.ranking();

    if let Some(sweep) = std::env::var_os("AIGREP_SEMANTIC_EVAL_SWEEP") {
        // `AIGREP_SEMANTIC_EVAL_SWEEP=0.8,0.82` sweeps those thresholds instead.
        let mut thresholds: Vec<f32> = sweep
            .to_string_lossy()
            .split(',')
            .filter_map(|t| t.trim().parse().ok())
            .collect();
        if thresholds.is_empty() {
            thresholds = vec![0.54, 0.55, 0.56, 0.57, 0.58, 0.59, 0.60];
        }
        // Where the expected Sessions and the nonsense Queries sit by similarity alone.
        let open = Ranking {
            threshold: None,
            k: ranking.k,
        };
        let mut targets: Vec<(f32, &str)> = CASES
            .iter()
            .map(|(text, expected)| {
                (
                    best_similarity(&search(&core, text, open), Some(expected)),
                    *text,
                )
            })
            .collect();
        targets.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut nonsense: Vec<(f32, &str)> = NONSENSE
            .iter()
            .map(|text| (best_similarity(&search(&core, text, open), None), *text))
            .collect();
        nonsense.sort_by(|a, b| a.0.total_cmp(&b.0));
        eprintln!("expected session's best similarity, lowest first:");
        for (sim, text) in &targets {
            eprintln!("  {sim:.3} {text}");
        }
        eprintln!("nonsense queries' best similarity:");
        for (sim, text) in &nonsense {
            eprintln!("  {sim:.3} {text}");
        }
        let mut grid = vec![];
        for &threshold in &thresholds {
            for k in [1.0, 5.0, 10.0, 20.0, 60.0] {
                grid.push(Ranking {
                    threshold: Some(threshold),
                    k,
                });
            }
        }
        eprintln!("threshold    k  recall@1 recall@3   MRR  nonsense hits");
        for (r, s) in grid.iter().zip(scores(&core, &grid)) {
            eprintln!(
                "{:9.2} {:4.0} {:9.2} {:8.2} {:5.2} {:13.1}",
                r.threshold.unwrap_or_default(),
                r.k,
                s.recall_at_1,
                s.recall_at_3,
                s.mrr,
                s.nonsense_hits
            );
        }
    }

    let s = scores(&core, &[ranking]).remove(0);
    eprintln!(
        "{} with {ranking:?}: recall@1 {:.2}, recall@3 {:.2}, MRR {:.2}, {:.1} hits per nonsense Query; not in the first 3: {:?}",
        manifest.id, s.recall_at_1, s.recall_at_3, s.mrr, s.nonsense_hits, s.misses
    );
    assert!(s.recall_at_3 >= MIN_RECALL_AT_3, "{s:#?}");
    assert!(s.mrr >= MIN_MRR, "{s:#?}");
    assert!(s.nonsense_hits <= MAX_NONSENSE_HITS, "{s:#?}");
}
