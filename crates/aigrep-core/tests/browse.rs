//! Seam 1: what the TUI reads besides search results (index stats, a session's messages).

mod common;

use aigrep_core::{Aigrep, HarnessId, Role, SessionKey};
use common::Fixture;

fn opened(fx: &Fixture) -> Aigrep {
    let mut core = Aigrep::open(fx.env()).unwrap();
    core.rescan(&mut |_| {}).unwrap();
    core
}

#[test]
fn stats_count_visible_sessions_projects_and_harnesses() {
    let fx = Fixture::new("cla");
    let stats = opened(&fx).stats().unwrap();

    // main session + its subagent in /tmp/demo, one session in /tmp/gone (`.orphaned-` and
    // `.superseded-` copies are not read).
    assert_eq!(stats.sessions, 3);
    assert_eq!(stats.projects, 2);
    assert_eq!(stats.harnesses, vec![(HarnessId::Cla, 3)]);
    assert_eq!(stats.stores, 1);
    assert!(stats.store_bytes > 0);
    assert!(stats.index_bytes > 0);
}

#[test]
fn stats_of_an_empty_index_are_zero() {
    let fx = Fixture::empty();
    let stats = opened(&fx).stats().unwrap();
    assert_eq!(stats.sessions, 0);
    assert_eq!(stats.projects, 0);
    assert!(stats.harnesses.is_empty());
}

#[test]
fn session_messages_come_back_in_order_and_redacted() {
    let fx = Fixture::new("cla");
    let core = opened(&fx);
    let key = SessionKey {
        harness: HarnessId::Cla,
        id: "11111111-1111-4111-8111-111111111111".into(),
    };
    let messages = core.session_messages(&key).unwrap();

    assert!(messages.len() > 4);
    assert!(messages.windows(2).all(|w| w[0].idx < w[1].idx));
    assert_eq!(messages[0].role, Role::User);
    assert_eq!(
        messages[0].text,
        "Why does the API client keep failing with a Rate Limit error?"
    );
}

#[test]
fn session_messages_of_an_unknown_session_are_empty() {
    let fx = Fixture::new("cla");
    let key = SessionKey {
        harness: HarnessId::Cla,
        id: "nope".into(),
    };
    assert!(opened(&fx).session_messages(&key).unwrap().is_empty());
}
