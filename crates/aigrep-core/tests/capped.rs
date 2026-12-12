//! Seam 1: how a search stays fast when a query hits most messages: hits come back with their
//! text up to a budget, counts still cover every hit, and scans stop early (`partial`).

mod common;

use std::fs;
use std::path::Path;

use aigrep_core::{Aigrep, MatchMode, Query, SearchResults, HITS_PER_SESSION};
use common::Fixture;

/// `sessions` Claude Code sessions of `messages` user messages each, all saying `text`. Session
/// `i` was updated on day `i` (later is newer).
fn home_with(home: &Path, sessions: usize, messages: usize, text: &str) {
    let dir = home.join(".claude/projects/-work-app");
    fs::create_dir_all(&dir).unwrap();
    for i in 0..sessions {
        let id = format!("{i:08}-0000-4000-8000-000000000000");
        let mut lines = String::new();
        for m in 0..messages {
            lines += &format!(
                concat!(
                    r#"{{"type":"user","cwd":"/work/app","sessionId":"{id}","#,
                    r#""timestamp":"2026-{mo:02}-{d:02}T10:{m:02}:00.000Z","uuid":"u-{m}","#,
                    r#""message":{{"role":"user","content":"{text} {m}"}}}}"#,
                    "\n"
                ),
                id = id,
                mo = 1 + i / 28,
                d = 1 + i % 28,
                m = m,
                text = text,
            );
        }
        fs::write(dir.join(format!("{id}.jsonl")), lines).unwrap();
    }
}

fn indexed(sessions: usize, messages: usize, text: &str) -> (Fixture, Aigrep) {
    let fx = Fixture::empty();
    home_with(fx.home.path(), sessions, messages, text);
    let mut core = Aigrep::open(fx.env()).unwrap();
    core.rescan(&mut |_| {}).unwrap();
    (fx, core)
}

fn shown(results: &SearchResults) -> usize {
    results
        .groups
        .iter()
        .flat_map(|g| &g.sessions)
        .map(|s| s.hits.len())
        .sum()
}

#[test]
fn a_capped_query_returns_the_first_hits_of_each_session_but_counts_them_all() {
    let (_fx, core) = indexed(3, HITS_PER_SESSION + 5, "rate limit");
    let results = core.search(&Query::literal("rate limit")).unwrap();

    assert_eq!(results.hit_count, 3 * (HITS_PER_SESSION + 5));
    assert_eq!(results.session_count, 3);
    assert!(!results.partial);
    for s in results.groups.iter().flat_map(|g| &g.sessions) {
        assert_eq!(s.hit_count, HITS_PER_SESSION + 5);
        assert_eq!(s.hits.len(), HITS_PER_SESSION);
        // The first hits, in message order.
        let idx: Vec<u32> = s.hits.iter().map(|h| h.hit.msg_idx).collect();
        assert_eq!(idx, (0..HITS_PER_SESSION as u32).collect::<Vec<_>>());
    }
}

#[test]
fn sessions_past_the_hit_budget_are_listed_without_hits() {
    let (_fx, core) = indexed(4, 10, "rate limit");
    let query = Query::literal("rate limit").with_max_hits(Some(15));
    let results = core.search(&query).unwrap();

    assert_eq!(results.session_count, 4);
    assert_eq!(results.hit_count, 40);
    assert_eq!(shown(&results), 15);
    let per_session: Vec<(usize, usize)> = results.groups[0]
        .sessions
        .iter()
        .map(|s| (s.hits.len(), s.hit_count))
        .collect();
    assert_eq!(per_session, [(10, 10), (5, 10), (0, 10), (0, 10)]);
}

#[test]
fn an_uncapped_query_returns_every_hit() {
    let (_fx, core) = indexed(3, HITS_PER_SESSION + 5, "rate limit");
    for query in [
        Query::literal("rate limit"),
        Query::literal("ra"),
        Query::new("rate.limit", MatchMode::Regex),
        Query::new("ratelimit", MatchMode::Fuzzy),
    ] {
        let results = core.search(&query.with_max_hits(None)).unwrap();
        assert_eq!(shown(&results), 3 * (HITS_PER_SESSION + 5));
        assert_eq!(results.hit_count, shown(&results));
        assert!(!results.partial);
    }
}

#[test]
fn a_capped_scan_reads_the_newest_sessions_first_and_stops_once_it_has_enough() {
    let (_fx, core) = indexed(6, 10, "rate limit");
    // `ra` is too short for the trigram index: every message is read until the budget is met.
    let query = Query::literal("ra").with_max_hits(Some(25));
    let results = core.search(&query).unwrap();

    assert!(results.partial);
    let ids: Vec<&str> = results.groups[0]
        .sessions
        .iter()
        .map(|s| &s.session.key.id[..8])
        .collect();
    assert_eq!(ids, ["00000005", "00000004", "00000003"]);
    assert_eq!(results.hit_count, 30);
}

#[test]
fn a_scan_that_reads_every_session_is_not_partial() {
    let (_fx, core) = indexed(3, 2, "rate limit");
    let results = core.search(&Query::literal("ra")).unwrap();
    assert!(!results.partial);
    assert_eq!(results.hit_count, 6);
}

#[test]
fn a_session_past_the_budget_gets_its_hits_on_demand() {
    let (_fx, core) = indexed(4, HITS_PER_SESSION + 5, "rate limit");
    for query in [
        Query::literal("rate limit"),
        Query::literal("ra"),
        Query::new("rate.limit", MatchMode::Regex),
        Query::new("ratelimit", MatchMode::Fuzzy),
    ] {
        let query = query.with_max_hits(Some(5));
        let results = core.search(&query).unwrap();
        // Exact queries list every session (the last without hits); scans stop early.
        let last = results.groups[0].sessions.last().unwrap();
        assert!(last.hits.len() < last.hit_count, "{:?}", query.text);
        let hits = core.session_hits(&last.session.key, &query).unwrap();
        // Every hit of the session, in message order, with its text and ranges.
        assert_eq!(hits.len(), HITS_PER_SESSION + 5, "{:?}", query.text);
        let idx: Vec<u32> = hits.iter().map(|h| h.hit.msg_idx).collect();
        assert_eq!(idx, (0..(HITS_PER_SESSION + 5) as u32).collect::<Vec<_>>());
        assert!(hits.iter().all(|h| h.hit.session == last.session.key
            && h.text.starts_with("rate limit")
            && !h.hit.ranges.is_empty()));
    }
}

#[test]
fn session_hits_apply_the_role_facet() {
    let (_fx, core) = indexed(1, 3, "rate limit");
    let results = core.search(&Query::literal("rate")).unwrap();
    let key = &results.groups[0].sessions[0].session.key;
    assert_eq!(
        core.session_hits(key, &Query::literal("rate role:user"))
            .unwrap()
            .len(),
        3
    );
    assert!(core
        .session_hits(key, &Query::literal("rate role:agent"))
        .unwrap()
        .is_empty());
    assert!(core
        .session_hits(key, &Query::literal("harness:cla"))
        .unwrap()
        .is_empty());
}

/// One Claude Code session `id` updated on `day` (`2026-MM-DD`), one user message per text.
fn session(home: &Path, id: &str, day: &str, texts: &[String]) {
    let dir = home.join(".claude/projects/-work-app");
    fs::create_dir_all(&dir).unwrap();
    let mut lines = String::new();
    for (m, text) in texts.iter().enumerate() {
        lines += &format!(
            concat!(
                r#"{{"type":"user","cwd":"/work/app","sessionId":"{id}","#,
                r#""timestamp":"{day}T10:{m:02}:00.000Z","uuid":"u-{m}","#,
                r#""message":{{"role":"user","content":"{text}"}}}}"#,
                "\n"
            ),
            id = id,
            day = day,
            m = m,
            text = text,
        );
    }
    fs::write(dir.join(format!("{id}.jsonl")), lines).unwrap();
}

#[test]
fn literal_relevance_stays_bm25_when_facets_narrow_a_huge_match() {
    let fx = Fixture::empty();
    // 10,100 old messages say zork: more than the bm25 cutoff before facets.
    for i in 0..101 {
        let texts: Vec<String> = (0..100).map(|m| format!("zork filler {m}")).collect();
        let id = format!("{i:08}-0000-4000-8000-000000000000");
        session(
            fx.home.path(),
            &id,
            &format!("2026-0{}-{:02}", 1 + i / 28, 1 + i % 28),
            &texts,
        );
    }
    // Two recent sessions of the same age: one short message saying it thrice (the best bm25),
    // and three long messages saying it once each (the most hits).
    let best = "aaaaaaaa-0000-4000-8000-000000000000";
    let most = "bbbbbbbb-0000-4000-8000-000000000000";
    session(
        fx.home.path(),
        best,
        "2026-12-01",
        &["zork zork zork".into()],
    );
    let long = |m: usize| {
        format!(
            "zork {m} {}",
            "and then some more words to pad it out ".repeat(8)
        )
    };
    session(
        fx.home.path(),
        most,
        "2026-12-01",
        &[long(0), long(1), long(2)],
    );
    let mut core = Aigrep::open(fx.env()).unwrap();
    core.rescan(&mut |_| {}).unwrap();

    for text in ["zork after:2026-11-01", "zork zo after:2026-11-01"] {
        let results = core.search(&Query::literal(text)).unwrap();
        let ids: Vec<&str> = results.groups[0]
            .sessions
            .iter()
            .map(|s| s.session.key.id.as_str())
            .collect();
        assert_eq!(ids, [best, most], "{text}");
        assert!(results.groups[0].sessions[1].relevance < 1.0, "{text}");
    }
}
