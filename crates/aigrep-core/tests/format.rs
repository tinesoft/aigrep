//! The formatting helpers every front end shares.

use aigrep_core::format::{ago, bytes};
use chrono::{Duration, TimeZone, Utc};

#[test]
fn ago_reads_as_index_freshness() {
    let now = Utc.with_ymd_and_hms(2026, 3, 10, 12, 0, 0).unwrap();
    assert_eq!(ago(now, now), "just now");
    assert_eq!(ago(now, now + Duration::minutes(5)), "just now");
    assert_eq!(ago(now, now - Duration::minutes(2)), "2m ago");
    assert_eq!(ago(now, now - Duration::hours(3)), "3h ago");
    assert_eq!(ago(now, now - Duration::days(5)), "5d ago");
}

#[test]
fn bytes_read_as_decimal_units() {
    assert_eq!(bytes(512), "512 B");
    assert_eq!(bytes(12_345), "12 KB");
    assert_eq!(bytes(84_000_000), "84 MB");
    assert_eq!(bytes(1_900_000_000), "1.9 GB");
    assert_eq!(bytes(42_000_000_000), "42 GB");
}
