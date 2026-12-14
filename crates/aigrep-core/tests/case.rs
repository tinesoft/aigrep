//! Seam 1: the case option (`[search] case`) in each match mode.

mod common;

use aigrep_core::config::Case;
use aigrep_core::{Aigrep, MatchMode, Query, Search};
use common::Fixture;

const S1: &str = "11111111-1111-4111-8111-111111111111";
const S2: &str = "22222222-2222-4222-8222-222222222222";
const SUB: &str = "agent-a1b2c3";

fn run(text: &str, mode: MatchMode, case: Case) -> Search {
    let fx = Fixture::new("cla");
    let mut core = Aigrep::open(fx.env()).unwrap();
    core.rescan(&mut |_| {}).unwrap();
    core.search(&Query::new(text, mode).with_case(case))
        .unwrap()
}

/// Every hit's marked text, per hit, sorted.
fn marked(results: &Search) -> Vec<Vec<String>> {
    let mut out: Vec<Vec<String>> = results
        .groups
        .iter()
        .flat_map(|g| &g.sessions)
        .flat_map(|s| &s.hits)
        .map(|h| {
            h.hit
                .ranges
                .iter()
                .map(|r| h.text[r.clone()].to_string())
                .collect()
        })
        .collect();
    out.sort();
    out
}

fn sessions(results: &Search) -> Vec<String> {
    let mut ids: Vec<String> = results
        .groups
        .iter()
        .flat_map(|g| &g.sessions)
        .map(|s| s.session.key.id.clone())
        .collect();
    ids.sort();
    ids
}

fn words(marks: &[&str]) -> Vec<String> {
    marks.iter().map(|s| s.to_string()).collect()
}

#[test]
fn smart_case_is_the_default() {
    assert_eq!(Query::literal("x").case, Case::Smart);
}

#[test]
fn literal_smart_ignores_case_until_the_query_has_a_capital() {
    let lower = run("rate limit", MatchMode::Literal, Case::Smart);
    assert_eq!(lower.hit_count, 5);
    assert!(marked(&lower).contains(&words(&["Rate", "Limit"])));
    assert!(marked(&lower).contains(&words(&["rate", "limit"])));

    let upper = run("Rate Limit", MatchMode::Literal, Case::Smart);
    assert_eq!(marked(&upper), [words(&["Rate", "Limit"])]);
}

#[test]
fn literal_ignore_always_folds_case() {
    let results = run("RATE LIMIT", MatchMode::Literal, Case::Ignore);
    assert_eq!(results.hit_count, 5);
    assert!(marked(&results).contains(&words(&["Rate", "Limit"])));
}

#[test]
fn literal_exact_never_folds_case() {
    let lower = run("rate limit", MatchMode::Literal, Case::Exact);
    assert_eq!(lower.hit_count, 4);
    assert!(marked(&lower)
        .iter()
        .all(|m| m.iter().all(|w| w == "rate" || w == "limit")));
    let upper = run("Rate Limit", MatchMode::Literal, Case::Exact);
    assert_eq!(marked(&upper), [words(&["Rate", "Limit"])]);
    assert_eq!(run("RATE", MatchMode::Literal, Case::Exact).hit_count, 0);
    // Short terms scan, with the same check.
    assert_eq!(run("Ok", MatchMode::Literal, Case::Exact).hit_count, 0);
}

#[test]
fn literal_exact_applies_to_minus_terms() {
    // Only S1 holds a capital "Rate".
    let exact = run("limit -Rate", MatchMode::Literal, Case::Exact);
    assert_eq!(sessions(&exact), [S2, SUB]);
    let ignore = run("limit -Rate", MatchMode::Literal, Case::Ignore);
    assert!(sessions(&ignore)
        .iter()
        .all(|s| s != S1 && s != S2 && s != SUB));
}

#[test]
fn regex_follows_each_case_choice() {
    let smart = run("rate.limit", MatchMode::Regex, Case::Smart);
    assert!(marked(&smart).contains(&words(&["Rate Limit"])));
    assert!(marked(&smart).contains(&words(&["rate limit"])));
    assert_eq!(
        marked(&run("Rate.Limit", MatchMode::Regex, Case::Smart)),
        [words(&["Rate Limit"])]
    );
    // Escapes like \W are not capitals.
    assert!(marked(&run(r"rate\Wlimit", MatchMode::Regex, Case::Smart))
        .contains(&words(&["Rate Limit"])));

    let ignore = run("RATE.LIMIT", MatchMode::Regex, Case::Ignore);
    assert!(marked(&ignore).contains(&words(&["Rate Limit"])));
    assert!(marked(&ignore).contains(&words(&["rate limit"])));

    let exact = run("rate.limit", MatchMode::Regex, Case::Exact);
    assert!(!exact.groups.is_empty());
    assert!(marked(&exact).iter().all(|m| m == &words(&["rate limit"])));
}

#[test]
fn fuzzy_follows_each_case_choice() {
    let joined = |results: &Search| -> Vec<String> {
        marked(results).into_iter().map(|m| m.concat()).collect()
    };
    for case in [Case::Smart, Case::Exact] {
        let found = joined(&run("RateLim", MatchMode::Fuzzy, case));
        assert!(!found.is_empty(), "{case:?}");
        assert!(found.iter().all(|m| m == "RateLim"), "{case:?}: {found:?}");
    }
    let found = joined(&run("ratelim", MatchMode::Fuzzy, Case::Smart));
    assert!(found.contains(&"RateLim".to_string()), "{found:?}");
    assert!(found.contains(&"ratelim".to_string()), "{found:?}");
    let found = joined(&run("RATELIM", MatchMode::Fuzzy, Case::Ignore));
    assert!(found.contains(&"RateLim".to_string()), "{found:?}");
    assert!(found.contains(&"ratelim".to_string()), "{found:?}");
    let found = joined(&run("ratelim", MatchMode::Fuzzy, Case::Exact));
    assert!(!found.contains(&"RateLim".to_string()), "{found:?}");
}
