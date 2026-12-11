//! Per-adapter snapshots of the sessions and warnings read from each fixture home.

mod common;

use aigrep_core::adapters::{registry, Adapter, Collect};
use aigrep_core::{Env, HarnessId, Role};
use common::fixture_home;

fn read_all(code: HarnessId) -> Collect {
    let home = fixture_home(code.code());
    let env = Env::new(home.clone(), home.join(".local/share"), []);
    let adapter: &dyn Adapter = *registry().iter().find(|a| a.info().id == code).unwrap();
    let mut sink = Collect::default();
    for file in adapter.discover(&env) {
        adapter.read(&file, &env, &mut sink);
    }
    for s in &mut sink.sessions {
        s.source_path = s.source_path.strip_prefix(&home).unwrap().to_path_buf();
    }
    sink
}

#[test]
fn claude_code_sessions() {
    let read = read_all(HarnessId::Cla);
    insta::assert_yaml_snapshot!("cla_sessions", read.sessions);
    insta::assert_yaml_snapshot!("cla_warnings", read.warnings);
}

#[test]
fn claude_code_splits_mixed_records_in_order_with_one_role_each() {
    let read = read_all(HarnessId::Cla);
    let main = read
        .sessions
        .iter()
        .find(|s| s.key.id.starts_with("1111"))
        .unwrap();
    let roles: Vec<(Role, &str)> = main
        .messages
        .iter()
        .map(|m| (m.role, m.text.lines().next().unwrap_or("")))
        .collect();
    assert_eq!(
        roles,
        [
            (
                Role::User,
                "Why does the API client keep failing with a Rate Limit error?"
            ),
            (Role::Agent, "Let me look at the client."),
            (Role::Tool, "Grep /tmp/demo/src retry"),
            (
                Role::Agent,
                "The client retries without backoff, so the rate limit trips."
            ),
            (Role::Code, "let delay = backoff(attempt);"),
            (Role::Agent, "That spaces out the requests."),
            (Role::Diff, "/tmp/demo/src/client.rs"),
            (Role::Shell, "cargo test"),
            (Role::Shell, "cargo clippy"),
            (Role::User, "/compact keep rate limit notes"),
        ]
    );
    let idx: Vec<u32> = main.messages.iter().map(|m| m.idx).collect();
    assert_eq!(idx, (0..10).collect::<Vec<_>>());
}

#[test]
fn claude_code_subagents_are_sessions_in_the_parents_project() {
    let read = read_all(HarnessId::Cla);
    let sub = read
        .sessions
        .iter()
        .find(|s| s.key.id == "agent-a1b2c3")
        .unwrap();
    assert_eq!(sub.kind, aigrep_core::SessionKind::Subagent);
    assert_eq!(
        sub.parent.as_ref().unwrap().id,
        "11111111-1111-4111-8111-111111111111"
    );
    assert_eq!(
        sub.project.as_deref(),
        Some(std::path::Path::new("/tmp/demo"))
    );
    assert!(sub.resume_off.is_some());
}
