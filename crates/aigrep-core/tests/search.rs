//! Seam 1: the `aigrep-core` facade, run against a fake home.

mod common;

use aigrep_core::{Aigrep, HarnessId, Query, Role, SearchResults};
use common::{manifest, Fixture};

fn search(fx: &Fixture, text: &str) -> SearchResults {
    let mut core = Aigrep::open(fx.env()).unwrap();
    core.rescan(&mut |_| {}).unwrap();
    core.search(&Query::literal(text)).unwrap()
}

/// (session id, role, hit text) for every hit, in result order.
fn hits(results: &SearchResults) -> Vec<(String, Role, String)> {
    results
        .groups
        .iter()
        .flat_map(|g| &g.sessions)
        .flat_map(|s| {
            s.hits
                .iter()
                .map(|h| (s.session.key.id.clone(), h.role, h.text.clone()))
        })
        .collect()
}

#[test]
fn literal_search_matches_messages_holding_every_term_in_any_order() {
    let fx = Fixture::new("cla");
    let results = search(&fx, "rate limit");

    assert_eq!(results.groups.len(), 1);
    assert_eq!(results.groups[0].harness, Some(HarnessId::Cla));
    let mut found = hits(&results);
    found.sort();
    assert_eq!(
        found,
        vec![
            (
                "11111111-1111-4111-8111-111111111111".into(),
                Role::User,
                "/compact keep rate limit notes".into()
            ),
            (
                "11111111-1111-4111-8111-111111111111".into(),
                Role::User,
                "Why does the API client keep failing with a Rate Limit error?".into()
            ),
            (
                "11111111-1111-4111-8111-111111111111".into(),
                Role::Agent,
                "The client retries without backoff, so the rate limit trips.".into()
            ),
            (
                "22222222-2222-4222-8222-222222222222".into(),
                Role::Agent,
                "Added the form. There is no limit on the rate of attempts yet.".into()
            ),
            (
                "agent-a1b2c3".into(),
                Role::User,
                "Find every place that handles the rate limit header".into()
            ),
        ]
    );
    assert_eq!(results.hit_count, 5);
    assert_eq!(results.session_count, 3);
}

#[test]
fn hit_ranges_cover_each_term_ignoring_case() {
    let fx = Fixture::new("cla");
    let results = search(&fx, "rate limit");
    let hit = results
        .groups
        .iter()
        .flat_map(|g| &g.sessions)
        .flat_map(|s| &s.hits)
        .find(|h| h.text.starts_with("Why does"))
        .unwrap();
    let marked: Vec<&str> = hit
        .hit
        .ranges
        .iter()
        .map(|r| &hit.text[r.clone()])
        .collect();
    assert_eq!(marked, ["Rate", "Limit"]);
}

#[test]
fn short_terms_still_match() {
    let fx = Fixture::new("cla");
    let found = hits(&search(&fx, "4"));
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].1, Role::Shell);
    assert!(found[0].2.starts_with("cargo test"));
}

#[test]
fn sessions_are_ordered_by_relevance_with_the_best_first() {
    let fx = Fixture::new("cla");
    let results = search(&fx, "rate limit");
    let sessions = &results.groups[0].sessions;
    assert_eq!(sessions[0].relevance, 1.0);
    assert!(sessions
        .windows(2)
        .all(|w| w[0].relevance >= w[1].relevance));
}

#[test]
fn the_index_lives_under_aigrep_home_and_the_store_is_untouched() {
    let fx = Fixture::new("cla");
    let before = manifest(fx.home.path());
    let core_path = {
        let mut core = Aigrep::open(fx.env()).unwrap();
        core.rescan(&mut |_| {}).unwrap();
        core.index_path().to_path_buf()
    };
    assert!(core_path.starts_with(fx.aigrep_home.path()));
    assert!(core_path.exists());
    assert_eq!(manifest(fx.home.path()), before);
}

#[test]
fn rescan_reports_progress_per_harness() {
    let fx = Fixture::new("cla");
    let mut core = Aigrep::open(fx.env()).unwrap();
    let mut events = vec![];
    core.rescan(&mut |p| events.push(p)).unwrap();
    let last = events.last().unwrap();
    assert_eq!(last.done, last.total);
    assert!(events.iter().all(|p| p.harness == HarnessId::Cla));
}
