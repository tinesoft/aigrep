//! Seam 1: secrets planted in a store never reach the index.

mod common;

use aigrep_core::{Aigrep, Query};
use common::Fixture;

/// The fake secrets planted in `fixtures/secrets` (random; not real credentials).
const PLANTED: [&str; 3] = [
    "ghp_eJGSSuZoaI0pNbmzNeN6vtVu8JfWJ7pq3wET",
    "ghp_bY6eNZV0oEhTzxePtzPeV0RFSWNAO9kndyTZ",
    "Q4yWzSDWQwzSuL8tJNonKSf6e5vX",
];

fn indexed(fx: &Fixture) -> Aigrep {
    let mut core = Aigrep::open(fx.env()).unwrap();
    core.rescan(&mut |_| {}).unwrap();
    core
}

#[test]
fn planted_secrets_are_absent_from_the_index_files() {
    let fx = Fixture::new("secrets");
    let core = indexed(&fx);
    let path = core.index_path().to_path_buf();
    drop(core);

    let mut files = 0;
    for entry in std::fs::read_dir(path.parent().unwrap()).unwrap() {
        let bytes = std::fs::read(entry.unwrap().path()).unwrap();
        files += 1;
        for secret in PLANTED {
            let found = bytes.windows(secret.len()).any(|w| w == secret.as_bytes());
            assert!(!found, "{secret} is in the index");
        }
    }
    assert!(files > 0);
}

#[test]
fn hits_show_the_redaction_marker_with_the_vendor_prefix() {
    let fx = Fixture::new("secrets");
    let core = indexed(&fx);
    let results = core.search(&Query::literal("planted token")).unwrap();
    let mut texts: Vec<_> = results
        .groups
        .iter()
        .flat_map(|g| &g.sessions)
        .flat_map(|s| &s.hits)
        .map(|h| h.text.as_str())
        .collect();
    texts.sort();
    assert_eq!(
        texts,
        [
            "Revoke the planted token ghp_…████████ first, then rotate DB_PASSWORD.",
            "The planted token ghp_…████████ stopped working, and DB_PASSWORD=xxx…████████ is in .env",
        ]
    );
}

#[test]
fn searching_for_a_secret_finds_nothing() {
    let fx = Fixture::new("secrets");
    let core = indexed(&fx);
    for secret in PLANTED {
        let results = core.search(&Query::literal(&secret[4..20])).unwrap();
        assert_eq!(results.hit_count, 0, "{secret}");
    }
}

#[test]
fn a_rescan_measures_redaction_throughput() {
    let fx = Fixture::new("secrets");
    let mut core = Aigrep::open(fx.env()).unwrap();
    let first = core.rescan(&mut |_| {}).unwrap();
    assert!(first.redacted_bytes > 0);
    assert!(first.redaction_time > std::time::Duration::ZERO);
    assert!(first.redaction_throughput() > 0.0);

    // Nothing changed: nothing is redacted again.
    let again = core.rescan(&mut |_| {}).unwrap();
    assert_eq!(again.redacted_bytes, 0);
    assert_eq!(again.redaction_throughput(), 0.0);
}
