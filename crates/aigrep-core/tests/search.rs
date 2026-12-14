//! Seam 1: the `aigrep-core` facade, run against a fake home.

mod common;

use aigrep_core::{Aigrep, HarnessId, Query, Role, Search};
use common::{manifest, Fixture};

fn search(fx: &Fixture, text: &str) -> Search {
    let mut core = Aigrep::open(fx.env()).unwrap();
    core.rescan(&mut |_| {}).unwrap();
    core.search(&Query::literal(text)).unwrap()
}

/// (session id, role, hit text) for every hit, in result order.
fn hits(results: &Search) -> Vec<(String, Role, String)> {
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

// ---- Full query language ----

use aigrep_core::config::Case;
use aigrep_core::{Error, Grouping, MatchMode, Sort};
use chrono::{DateTime, TimeZone, Utc};

const S1: &str = "11111111-1111-4111-8111-111111111111";
const S2: &str = "22222222-2222-4222-8222-222222222222";
const SUB: &str = "agent-a1b2c3";

fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 19, 9, 2, 0).unwrap()
}

fn run(fx: &Fixture, query: &Query) -> Search {
    let mut core = Aigrep::open(fx.env()).unwrap();
    core.rescan(&mut |_| {}).unwrap();
    core.search_at(query, now()).unwrap()
}

/// Session ids in result order.
fn sessions(results: &Search) -> Vec<String> {
    results
        .groups
        .iter()
        .flat_map(|g| &g.sessions)
        .map(|s| s.session.key.id.clone())
        .collect()
}

fn sorted_sessions(results: &Search) -> Vec<String> {
    let mut ids = sessions(results);
    ids.sort();
    ids
}

/// Every hit's marked text, per hit.
fn marked(results: &Search) -> Vec<Vec<String>> {
    results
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
        .collect()
}

#[test]
fn a_quoted_phrase_matches_only_that_phrase() {
    let fx = Fixture::new("cla");
    let results = run(&fx, &Query::literal("\"rate limit\""));
    assert_eq!(sorted_sessions(&results), [S1, SUB]);
    assert_eq!(results.hit_count, 4);
    assert!(marked(&results)
        .iter()
        .all(|m| m.len() == 1 && m[0].eq_ignore_ascii_case("rate limit")));
}

#[test]
fn a_minus_term_drops_every_session_that_mentions_it() {
    let fx = Fixture::new("cla");
    // S1 mentions backoff in other messages than the rate limit ones.
    let results = run(&fx, &Query::literal("rate limit -backoff"));
    assert_eq!(sorted_sessions(&results), [S2, SUB]);
    let results = run(&fx, &Query::literal("rate limit -\"no limit\""));
    assert_eq!(sorted_sessions(&results), [S1, SUB]);
    // Short exclusions scan.
    let results = run(&fx, &Query::literal("limit -4"));
    assert_eq!(sorted_sessions(&results), [S2, SUB]);
}

#[test]
fn literal_search_ignores_case_beyond_ascii() {
    let fx = Fixture::new("cla");
    assert_eq!(
        run(&fx, &Query::literal("RATE LIMIT").with_case(Case::Ignore)).hit_count,
        5
    );
}

#[test]
fn a_short_query_scans_and_ranks_by_hit_count() {
    let fx = Fixture::new("cla");
    let results = run(&fx, &Query::literal("ok"));
    // "Let me look" and "ok. 4 passed" in S1; nothing else holds "ok".
    assert_eq!(sessions(&results), [S1]);
    assert_eq!(
        marked(&results),
        [vec!["ok".to_string()], vec!["ok".to_string()]]
    );
    assert_eq!(results.groups[0].sessions[0].relevance, 1.0);
}

#[test]
fn regex_mode_treats_the_free_text_as_one_pattern() {
    let fx = Fixture::new("cla");
    let results = run(
        &fx,
        &Query::new("rate limit (error|trips)", MatchMode::Regex),
    );
    assert_eq!(sorted_sessions(&results), [S1]);
    let mut m = marked(&results);
    m.sort();
    assert_eq!(
        m,
        [
            vec!["Rate Limit error".to_string()],
            vec!["rate limit trips".to_string()]
        ]
    );
}

#[test]
fn regex_mode_ignores_case_unless_the_pattern_opts_in() {
    let fx = Fixture::new("cla");
    assert_eq!(
        run(&fx, &Query::new("rate.limit", MatchMode::Regex)).hit_count,
        4
    );
    let results = run(&fx, &Query::new("(?-i)Rate.Limit", MatchMode::Regex));
    assert_eq!(marked(&results), [vec!["Rate Limit".to_string()]]);
}

#[test]
fn regex_mode_keeps_unknown_word_colon_tokens_as_pattern_text() {
    let fx = Fixture::new("cla");
    let results = run(&fx, &Query::new(r"rs:\d+: retry", MatchMode::Regex));
    assert_eq!(marked(&results), [vec!["rs:12: retry".to_string()]]);
}

#[test]
fn regex_mode_still_applies_facets() {
    let fx = Fixture::new("cla");
    let results = run(&fx, &Query::new("role:agent rate.limit", MatchMode::Regex));
    assert_eq!(results.hit_count, 1);
    assert_eq!(marked(&results), [vec!["rate limit".to_string()]]);
}

#[test]
fn regex_without_a_literal_still_finds_short_matches() {
    let fx = Fixture::new("cla");
    let results = run(&fx, &Query::new(r"\d passed", MatchMode::Regex));
    assert_eq!(marked(&results), [vec!["4 passed".to_string()]]);
}

#[test]
fn an_invalid_regex_is_an_error() {
    let fx = Fixture::new("cla");
    let mut core = Aigrep::open(fx.env()).unwrap();
    core.rescan(&mut |_| {}).unwrap();
    let err = core
        .search(&Query::new("rate (", MatchMode::Regex))
        .unwrap_err();
    assert!(matches!(err, Error::InvalidRegex(_)), "{err:?}");
}

#[test]
fn fuzzy_mode_matches_every_atom_ignoring_case() {
    let fx = Fixture::new("cla");
    let results = run(
        &fx,
        &Query::new("RETR backof", MatchMode::Fuzzy).with_case(Case::Ignore),
    );
    let found: Vec<(String, Role)> = hits(&results)
        .into_iter()
        .map(|(id, role, _)| (id, role))
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    assert_eq!(
        found,
        [(S1.to_string(), Role::Agent), (S1.to_string(), Role::Diff)]
    );
    for hit in results.groups[0].sessions[0].hits.iter() {
        let chars: String = hit
            .hit
            .ranges
            .iter()
            .map(|r| &hit.text[r.clone()])
            .collect();
        assert_eq!(chars.to_lowercase().len(), "retrbackof".len(), "{chars}");
    }
}

#[test]
fn harness_facet_takes_codes_and_negation() {
    let fx = Fixture::new("cla");
    assert_eq!(
        run(&fx, &Query::literal("rate harness:cla,cdx")).session_count,
        3
    );
    assert_eq!(run(&fx, &Query::literal("rate harness:cdx")).hit_count, 0);
    assert_eq!(run(&fx, &Query::literal("rate -harness:cla")).hit_count, 0);
}

#[test]
fn role_facet_filters_hits() {
    let fx = Fixture::new("cla");
    let roles = |q: &str| {
        let mut r: Vec<Role> = hits(&run(&fx, &Query::literal(q)))
            .into_iter()
            .map(|h| h.1)
            .collect();
        r.sort();
        r
    };
    assert_eq!(roles("rate limit role:user"), [Role::User; 3]);
    assert_eq!(roles("rate limit -role:user"), [Role::Agent; 2]);
    assert_eq!(roles("rate limit role:agent,user").len(), 5);
}

#[test]
fn project_branch_and_model_facets_match_substrings() {
    let fx = Fixture::new("cla");
    let ids = |q: &str| sorted_sessions(&run(&fx, &Query::literal(q)));
    assert_eq!(ids("limit project:gone"), [S2]);
    assert_eq!(ids("limit project:demo,gone"), [S1, S2, SUB]);
    assert_eq!(ids("limit -project:demo"), [S2]);
    assert_eq!(ids("limit branch:FEATURE/"), [S2]);
    assert_eq!(ids("limit model:haiku"), [SUB]);
    // S1's models are opus and sonnet: any message's model matches.
    assert_eq!(ids("limit model:sonnet"), [S1, S2]);
    assert_eq!(ids("limit -model:sonnet"), [SUB]);
}

#[test]
fn project_facets_never_match_a_session_with_no_project() {
    let fx = Fixture::new("cla");
    let dir = fx.home.path().join(".claude/projects/-nowhere");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("55555555-5555-4555-8555-555555555555.jsonl"),
        r#"{"type":"user","sessionId":"55555555-5555-4555-8555-555555555555","timestamp":"2026-11-03T10:00:00.000Z","uuid":"u-1","message":{"role":"user","content":"limit without a home"}}
"#,
    )
    .unwrap();
    let ids = |q: &str| sorted_sessions(&run(&fx, &Query::literal(q)));
    assert!(ids("limit").contains(&"55555555-5555-4555-8555-555555555555".to_string()));
    assert_eq!(ids("limit project:o"), [S1, S2, SUB]);
    assert!(
        ids("limit -project:demo").contains(&"55555555-5555-4555-8555-555555555555".to_string())
    );
}

#[test]
fn after_and_before_take_dates_and_durations() {
    let fx = Fixture::new("cla");
    let ids = |q: &str| sorted_sessions(&run(&fx, &Query::literal(q)));
    assert_eq!(ids("limit after:2026-11-01"), [S1, SUB]);
    assert_eq!(ids("limit before:2026-11-01"), [S2]);
    assert_eq!(ids("limit -after:2026-11-01"), [S2]);
    // now() is 2026-12-19: S1 and SUB are 46 days old, S2 is 60.
    assert_eq!(ids("limit after:50d"), [S1, SUB]);
    assert_eq!(ids("limit after:7w"), [S1, SUB]);
    assert_eq!(ids("limit after:7d"), Vec::<String>::new());
}

#[test]
fn invalid_tokens_are_ignored_by_the_core() {
    let fx = Fixture::new("cla");
    assert_eq!(
        run(&fx, &Query::literal("rate limit foo:bar harness:xyz")).hit_count,
        5
    );
}

#[test]
fn relevance_is_hit_count_times_recency_when_scanning() {
    let fx = Fixture::new("cla");
    // "limit" in regex mode: S1 has 3 hits and SUB 1, both 46.79 days old; S2 has 1 hit, 60 days old.
    let results = run(&fx, &Query::new("limit", MatchMode::Regex));
    assert_eq!(sessions(&results), [S1, SUB, S2]);
    let rel: Vec<f32> = results.groups[0]
        .sessions
        .iter()
        .map(|s| s.relevance)
        .collect();
    // S1: 3 × (0.5 + 0.5·2^(−46.7868/30)) = 3 × 0.66968 = 2.00904; SUB: 1 × 0.66968 (24 min
    // younger, same to 4 places); S2: 1 × (0.5 + 0.5·0.25) = 0.625.
    assert_eq!(rel[0], 1.0);
    assert!((rel[1] - 0.66968 / 2.00904).abs() < 1e-3, "{rel:?}");
    assert!((rel[2] - 0.625 / 2.00904).abs() < 1e-3, "{rel:?}");
}

#[test]
fn recency_breaks_ties_between_equal_scores() {
    let fx = Fixture::new("cla");
    // One hit each: the newer subagent comes before the older S2.
    let results = run(&fx, &Query::new("limit (header|on)", MatchMode::Regex));
    assert_eq!(sessions(&results), [SUB, S2]);
}

#[test]
fn sort_orders_sessions_by_time() {
    let fx = Fixture::new("cla");
    let q = Query::literal("rate limit");
    assert_eq!(
        sessions(&run(&fx, &q.clone().with_sort(Sort::Newest))),
        [S1, SUB, S2]
    );
    assert_eq!(
        sessions(&run(&fx, &q.with_sort(Sort::Oldest))),
        [S2, SUB, S1]
    );
}

#[test]
fn subagent_sessions_can_be_left_out_of_results_without_touching_the_index() {
    let fx = Fixture::new("cla");
    let mut core = Aigrep::open(fx.env()).unwrap();
    core.rescan(&mut |_| {}).unwrap();
    let q = Query::literal("rate limit").with_sort(Sort::Newest);
    let at = |q: &Query| sessions(&core.search_at(q, now()).unwrap());

    assert_eq!(at(&q.clone().with_subagents(false)), [S1, S2]);
    // An empty query lists sessions: the filter holds there too.
    assert!(!at(&Query::literal("").with_subagents(false)).contains(&SUB.to_string()));
    // Back on, with no rescan in between.
    assert_eq!(at(&q), [S1, SUB, S2]);
}

#[test]
fn grouping_by_project_orders_groups_by_hit_count() {
    let fx = Fixture::new("cla");
    let results = run(
        &fx,
        &Query::literal("rate limit").with_grouping(Grouping::Project),
    );
    let groups: Vec<(&str, usize)> = results
        .groups
        .iter()
        .map(|g| (g.label.as_str(), g.hit_count))
        .collect();
    assert_eq!(groups, [("/tmp/demo", 4), ("/tmp/gone", 1)]);
}

#[test]
fn grouping_by_day_and_none() {
    let fx = Fixture::new("cla");
    let q = Query::literal("rate limit");
    let by_day = run(&fx, &q.clone().with_grouping(Grouping::Day));
    let labels: Vec<&str> = by_day.groups.iter().map(|g| g.label.as_str()).collect();
    assert_eq!(labels, ["2026-11-02", "2026-10-20"]);
    let flat = run(&fx, &q.with_grouping(Grouping::None));
    assert_eq!(flat.groups.len(), 1);
    assert_eq!(flat.groups[0].sessions.len(), 3);
}

#[test]
fn limit_keeps_the_first_sessions_in_sort_order() {
    let fx = Fixture::new("cla");
    let results = run(
        &fx,
        &Query::literal("rate limit")
            .with_sort(Sort::Oldest)
            .with_limit(Some(2)),
    );
    assert_eq!(sessions(&results), [S2, SUB]);
    assert_eq!(results.session_count, 2);
    assert_eq!(results.hit_count, 2);
}

#[test]
fn sessions_touching_a_file_match_by_path_suffix() {
    let fx = Fixture::new("cla");
    let mut core = Aigrep::open(fx.env()).unwrap();
    core.rescan(&mut |_| {}).unwrap();
    let ids = |p: &str| {
        core.sessions_touching(std::path::Path::new(p))
            .unwrap()
            .into_iter()
            .map(|s| s.key.id)
            .collect::<Vec<_>>()
    };
    assert_eq!(ids("src/client.rs"), [S1]);
    assert_eq!(ids("/tmp/demo/src/client.rs"), [S1]);
    assert_eq!(ids("client.rs"), [S1]);
    assert_eq!(ids("other/client.rs"), Vec::<String>::new());
    assert_eq!(ids("ent.rs"), Vec::<String>::new());
}

#[test]
fn a_query_without_positive_terms_lists_every_admitted_session_newest_first() {
    let fx = Fixture::new("cla");
    let every = sorted_sessions(&run(&fx, &Query::literal("")));
    assert!(every.len() >= 3, "{every:?}");
    // Facets alone admit sessions, without hit rows.
    let results = run(&fx, &Query::literal("project:demo,gone"));
    assert_eq!(sessions(&results), [S1, SUB, S2]);
    assert_eq!(results.hit_count, 0);
    assert!(results
        .groups
        .iter()
        .flat_map(|g| &g.sessions)
        .all(|s| s.hits.is_empty() && s.hit_count == 0));
    // Relevance is the recency weight: newest = 1.0, S2 (60 days) lower.
    let rel: Vec<f32> = results.groups[0]
        .sessions
        .iter()
        .map(|s| s.relevance)
        .collect();
    assert_eq!(rel[0], 1.0);
    assert!(rel[2] < rel[0], "{rel:?}");
    assert_eq!(results.session_count, 3);
    // Exclusions alone drop sessions from everything.
    let ids = sorted_sessions(&run(&fx, &Query::literal("-backoff")));
    assert!(!ids.contains(&S1.to_string()) && ids.contains(&S2.to_string()));
    assert_eq!(ids.len(), every.len() - 1);
    // Regex and fuzzy modes too.
    for mode in [MatchMode::Regex, MatchMode::Fuzzy] {
        assert_eq!(
            sorted_sessions(&run(&fx, &Query::new("project:gone", mode))),
            [S2]
        );
    }
}
