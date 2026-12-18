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

#[test]
fn transcript_marks_messages_cut_at_the_index_cap() {
    let fx = Fixture::new("cla");
    let dir = fx.home.path().join(".claude/projects/-tmp-big");
    std::fs::create_dir_all(&dir).unwrap();
    let id = "99999999-9999-4999-8999-999999999999";
    let line = |uuid: &str, text: &str| {
        format!(
            r#"{{"type":"user","cwd":"/tmp/big","sessionId":"{id}","timestamp":"2026-11-03T10:00:00.000Z","uuid":"{uuid}","message":{{"role":"user","content":"{text}"}}}}"#
        )
    };
    let big = "word ".repeat(20_000);
    let body = [line("u-1", "short question"), line("u-2", &big)].join("\n") + "\n";
    std::fs::write(dir.join(format!("{id}.jsonl")), body).unwrap();

    let core = opened(&fx);
    let key = SessionKey {
        harness: HarnessId::Cla,
        id: id.into(),
    };
    let t = core.transcript(&key).unwrap();

    assert_eq!(t.messages.len(), 2);
    assert!(!t.is_truncated(t.messages[0].idx));
    assert!(t.is_truncated(t.messages[1].idx));
    assert!(t.messages[1].text.len() <= 64 * 1024);
}

#[test]
fn projects_list_each_folder_once_with_its_sessions() {
    let fx = Fixture::new("cla");
    let projects = opened(&fx).projects().unwrap();
    let summary: Vec<_> = projects
        .iter()
        .map(|p| {
            (
                p.path.display().to_string(),
                p.sessions,
                p.harnesses.clone(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        vec![
            ("/tmp/demo".into(), 2, vec![HarnessId::Cla]),
            ("/tmp/gone".into(), 1, vec![HarnessId::Cla]),
        ]
    );
}

#[test]
fn a_session_is_looked_up_by_its_key() {
    let fx = Fixture::new("cla");
    let core = opened(&fx);
    let key = |id: &str| SessionKey {
        harness: HarnessId::Cla,
        id: id.into(),
    };

    let sub = core
        .session(&key("agent-a1b2c3"))
        .unwrap()
        .expect("subagent");
    assert_eq!(sub.kind, aigrep_core::SessionKind::Subagent);
    let parent = sub.parent.expect("parent");
    let main = core.session(&parent).unwrap().expect("parent session");
    assert_eq!(main.key.id, "11111111-1111-4111-8111-111111111111");
    assert_eq!(
        main.project.as_deref(),
        Some(std::path::Path::new("/tmp/demo"))
    );
    assert_eq!(core.session(&key("nope")).unwrap(), None);
    let other_harness = SessionKey {
        harness: HarnessId::Cdx,
        id: main.key.id.clone(),
    };
    assert_eq!(core.session(&other_harness).unwrap(), None);
}
