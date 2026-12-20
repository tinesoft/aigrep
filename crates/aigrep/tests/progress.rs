//! The progress line `index --semantic` and headless semantic searches print on stderr.

use std::time::Duration;

use aigrep::progress::describe;

#[test]
fn the_line_gives_coverage_messages_done_and_time_left() {
    let s = Duration::from_secs;
    assert_eq!(
        describe(1000, 100, 800, s(10)),
        "embedding · 30% semantic coverage · 100/800 messages · 1m 10s left"
    );
    assert_eq!(
        describe(1000, 799, 800, s(4000)),
        "embedding · 99% semantic coverage · 799/800 messages · 5s left"
    );
    assert_eq!(
        describe(1000, 800, 800, s(7300)),
        "embedding · 100% semantic coverage · 800/800 messages · done in 2h 01m"
    );
}
