//! Seam 1: the default date range (`[search] after`) and the facets that override it.

mod common;

use aigrep_core::config::After;
use aigrep_core::{Aigrep, Query};
use chrono::{DateTime, TimeZone, Utc};
use common::Fixture;

const S1: &str = "11111111-1111-4111-8111-111111111111";
const S2: &str = "22222222-2222-4222-8222-222222222222";
const SUB: &str = "agent-a1b2c3";

/// S1 and SUB are 46 days old, S2 is 60.
fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 19, 9, 2, 0).unwrap()
}

fn ids(fx: &Fixture, text: &str, after: After) -> Vec<String> {
    let mut core = Aigrep::open(fx.env()).unwrap();
    core.rescan(&mut |_| {}).unwrap();
    let results = core
        .search_at(&Query::literal(text).with_default_after(after), now())
        .unwrap();
    let mut ids: Vec<String> = results
        .groups
        .iter()
        .flat_map(|g| &g.sessions)
        .map(|s| s.session.key.id.clone())
        .collect();
    ids.sort();
    ids
}

#[test]
fn the_default_range_hides_older_sessions() {
    let fx = Fixture::new("cla");
    assert_eq!(ids(&fx, "limit", After::Any), [S1, S2, SUB]);
    assert_eq!(ids(&fx, "limit", After::Days90), [S1, S2, SUB]);
    assert_eq!(ids(&fx, "limit", After::Days30), Vec::<String>::new());
    assert_eq!(ids(&fx, "", After::Days30), Vec::<String>::new());
}

#[test]
fn a_typed_after_or_before_overrides_the_default_range() {
    let fx = Fixture::new("cla");
    assert_eq!(ids(&fx, "limit after:50d", After::Days7), [S1, SUB]);
    assert_eq!(ids(&fx, "limit before:2026-11-01", After::Days30), [S2]);
    assert_eq!(ids(&fx, "limit -after:2026-11-01", After::Days7), [S2]);
}
