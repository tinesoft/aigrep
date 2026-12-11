//! Per-adapter snapshots of the sessions and warnings read from each fixture home.

mod common;

use aigrep_core::adapters::{read_store, registry, Adapter, AdapterWarning, Collect};
use aigrep_core::{HarnessId, Role};
use common::Fixture;

/// Everything one adapter reads from a copy of its fixture home, the way the index reads it.
fn read_all(code: HarnessId) -> Collect {
    let fx = Fixture::new(code.code());
    let env = fx.env();
    let home = fx.home.path();
    let adapter: &dyn Adapter = *registry().iter().find(|a| a.info().id == code).unwrap();
    let mut sink = Collect::default();
    for file in adapter.discover(&env) {
        read_store(adapter, &file, &env, &mut sink);
    }
    for s in &mut sink.sessions {
        s.source_path = s.source_path.strip_prefix(home).unwrap().to_path_buf();
    }
    for w in &mut sink.warnings {
        if let AdapterWarning::StoreUnreadable { path, .. } = w {
            *path = path.strip_prefix(home).unwrap().to_path_buf();
        }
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

#[test]
fn codex_sessions() {
    let read = read_all(HarnessId::Cdx);
    insta::assert_yaml_snapshot!("cdx_sessions", read.sessions);
    insta::assert_yaml_snapshot!("cdx_warnings", read.warnings);
}

#[test]
fn codex_reads_live_archived_and_compressed_rollouts() {
    let read = read_all(HarnessId::Cdx);
    let mut ids: Vec<(&str, &str)> = read
        .sessions
        .iter()
        .map(|s| (&s.key.id[33..], s.store))
        .collect();
    ids.sort();
    assert_eq!(
        ids,
        [
            ("00a", "sessions"),
            ("00b", "sessions"),
            ("00c", "archived"),
            ("00d", "sessions")
        ]
    );
}

#[test]
fn codex_drops_injected_context_and_gives_each_message_one_role() {
    let read = read_all(HarnessId::Cdx);
    let a = read
        .sessions
        .iter()
        .find(|s| s.key.id.ends_with("00a"))
        .unwrap();
    let roles: Vec<(Role, &str)> = a
        .messages
        .iter()
        .map(|m| (m.role, m.text.lines().next().unwrap_or("")))
        .collect();
    assert_eq!(
        roles,
        [
            (Role::User, "Why do invoice totals drift by a cent?"),
            (Role::Shell, "rg -n round src/"),
            (Role::Diff, "*** Begin Patch"),
            (Role::Tool, "mcp__linear__search rounding"),
            (Role::Agent, "Totals were rounded per line. Round once:"),
            (Role::Code, "let total = lines.sum().round_dp(2);"),
            (Role::Agent, "That fixes the drift."),
            (Role::Shell, "cargo test"),
        ]
    );
    assert_eq!(a.title.as_deref(), Some("invoice cent drift"));
    assert_eq!(a.branch.as_deref(), Some("main"));
    assert_eq!(a.models, ["gpt-5.5-codex"]);
}

#[test]
fn opencode_sessions() {
    let read = read_all(HarnessId::Opc);
    insta::assert_yaml_snapshot!("opc_sessions", read.sessions);
    insta::assert_yaml_snapshot!("opc_warnings", read.warnings);
}

#[test]
fn opencode_reads_both_database_generations_and_the_legacy_json() {
    let read = read_all(HarnessId::Opc);
    let ids: Vec<(&str, &str, &str)> = read
        .sessions
        .iter()
        .map(|s| {
            let text = s.messages.first().map_or("", |m| m.text.as_str());
            (s.key.id.as_str(), s.store, text)
        })
        .collect();
    assert_eq!(
        ids,
        [
            ("ses_A", "db", "Why is checkout slow?"),
            ("ses_B", "db", "Round the cart total once"),
            ("ses_C", "db", "Find where the cart total is computed"),
            ("ses_D", "db", "Scaffold the gone service"),
            ("ses_E", "db", "Make the flaky payment test pass"),
            (
                "ses_A",
                "legacy",
                "STALE json copy of the checkout question"
            ),
            ("ses_F", "legacy", "Explain the webhook retry policy"),
        ]
    );
}

#[test]
fn opencode_splits_assistant_parts_into_one_role_each() {
    let read = read_all(HarnessId::Opc);
    let a = read.sessions.iter().find(|s| s.key.id == "ses_A").unwrap();
    let roles: Vec<(Role, &str)> = a
        .messages
        .iter()
        .map(|m| (m.role, m.text.lines().next().unwrap_or("")))
        .collect();
    assert_eq!(
        roles,
        [
            (Role::User, "Why is checkout slow?"),
            (Role::Agent, "Profiling the checkout query."),
            (Role::Shell, "cargo bench checkout"),
            (Role::Tool, "read /home/user/proj/shop/src/cart.rs"),
            (Role::Diff, "/home/user/proj/shop/src/cart.rs"),
            (Role::Agent, "Batch the queries:"),
            (Role::Code, "query_all(items)"),
            (Role::Shell, "git diff --stat"),
        ]
    );
    let c = read.sessions.iter().find(|s| s.key.id == "ses_C").unwrap();
    assert_eq!(c.kind, aigrep_core::SessionKind::Subagent);
    assert_eq!(c.parent.as_ref().unwrap().id, "ses_B");
    let b = read.sessions.iter().find(|s| s.key.id == "ses_B").unwrap();
    assert_eq!(
        b.project.as_deref(),
        Some(std::path::Path::new("/home/user/proj/shop"))
    );
}

#[test]
fn factory_droid_sessions() {
    let read = read_all(HarnessId::Fdr);
    insta::assert_yaml_snapshot!("fdr_sessions", read.sessions);
    insta::assert_yaml_snapshot!("fdr_warnings", read.warnings);
}

#[test]
fn factory_droid_reads_per_project_and_flat_sessions_with_one_role_each() {
    let read = read_all(HarnessId::Fdr);
    let ids: Vec<(&str, Option<&str>)> = read
        .sessions
        .iter()
        .map(|s| {
            (
                &s.key.id[33..],
                s.project.as_deref().and_then(|p| p.to_str()),
            )
        })
        .collect();
    assert_eq!(
        ids,
        [
            ("00a", Some("/home/user/proj/api")),
            ("00b", Some("/home/user/proj/gone")),
            ("00c", None),
        ]
    );
    let a = &read.sessions[0];
    let roles: Vec<(Role, &str)> = a
        .messages
        .iter()
        .map(|m| (m.role, m.text.lines().next().unwrap_or("")))
        .collect();
    assert_eq!(
        roles,
        [
            (Role::User, "Why does the webhook signature check fail?"),
            (Role::Agent, "Checking the verifier."),
            (Role::Tool, "Read /home/user/proj/api/src/verify.rs"),
            (Role::Shell, "cargo test verify"),
            (
                Role::Agent,
                "The body is re-serialized before hashing. Hash the raw bytes:"
            ),
            (Role::Code, "let sig = hmac(raw_body);"),
            (Role::Agent, "That keeps the signature stable."),
            (Role::Diff, "/home/user/proj/api/src/verify.rs"),
            (Role::Diff, "*** Begin Patch"),
            (Role::User, "thanks, run clippy too"),
        ]
    );
    assert!(a.messages[3].text.contains("FAILED"));
    assert_eq!(
        a.messages[8].files,
        [std::path::Path::new("/home/user/proj/api/src/raw.rs")]
    );
    assert_eq!(a.models, ["claude-opus-4-5"]);
    assert_eq!(a.title.as_deref(), Some("webhook signature check"));
    assert_eq!(read.sessions[1].title.as_deref(), Some("scaffold gone"));
}

/// Continue records no update time: `updated` (and `started`, for a session missing from the
/// index) is the copy's mtime, so it is pinned before the snapshot.
fn pin_file_times(read: &mut Collect) {
    let recent = chrono::Utc::now() - chrono::Duration::days(1);
    for s in &mut read.sessions {
        assert!(s.updated >= s.started);
        if s.started > recent {
            s.started = chrono::DateTime::UNIX_EPOCH;
        }
        s.updated = s.started;
    }
}

#[test]
fn continue_sessions() {
    let mut read = read_all(HarnessId::Cnt);
    pin_file_times(&mut read);
    insta::assert_yaml_snapshot!("cnt_sessions", read.sessions);
    insta::assert_yaml_snapshot!("cnt_warnings", read.warnings);
}

#[test]
fn continue_decodes_each_workspace_encoding_and_gives_one_role_each() {
    let read = read_all(HarnessId::Cnt);
    let ids: Vec<(&str, Option<&str>)> = read
        .sessions
        .iter()
        .map(|s| {
            (
                &s.key.id[33..],
                s.project.as_deref().and_then(|p| p.to_str()),
            )
        })
        .collect();
    assert_eq!(
        ids,
        [
            ("00a", Some("/home/user/proj/billing")),
            ("00b", Some("c:/Users/user/proj/win app")),
            ("00c", Some("/home/user/proj/wsl")),
            ("00d", Some("/home/user/proj/cli")),
        ]
    );
    let a = &read.sessions[0];
    let roles: Vec<(Role, &str)> = a
        .messages
        .iter()
        .map(|m| (m.role, m.text.lines().next().unwrap_or("")))
        .collect();
    assert_eq!(
        roles,
        [
            (
                Role::User,
                "Why does the invoice export drop the VAT column?"
            ),
            (Role::Agent, "Reading the exporter."),
            (Role::Tool, "read_file src/export.ts"),
            (Role::Shell, "npm test export"),
            (Role::Agent, "The column list omits VAT. Add it:"),
            (Role::Code, "export const columns = ['net', 'vat'];"),
            (Role::Diff, "src/export.ts"),
        ]
    );
    assert!(a.messages[2].text.contains("['net']"));
    assert!(a.messages[3].text.contains("VAT column missing"));
    assert_eq!(
        a.messages[6].text,
        "src/export.ts\n-['net']\n+['net', 'vat']"
    );
    assert_eq!(a.models, ["Claude Sonnet"]);
    assert_eq!(a.started.to_rfc3339(), "2025-12-04T09:00:00+00:00");
    let d = &read.sessions[3];
    assert_eq!(d.messages[1].text, "ls migrations\n0001_init.sql");
    let info = registry()
        .iter()
        .find(|a| a.info().id == HarnessId::Cnt)
        .unwrap()
        .info();
    assert!(matches!(
        info.stores[0].resume,
        aigrep_core::ResumeSpec::Unavailable { .. }
    ));
}

#[test]
fn vibe_sessions() {
    let read = read_all(HarnessId::Vib);
    insta::assert_yaml_snapshot!("vib_sessions", read.sessions);
    insta::assert_yaml_snapshot!("vib_warnings", read.warnings);
}

#[test]
fn vibe_reads_the_current_generation_and_the_legacy_folder_with_one_role_each() {
    let read = read_all(HarnessId::Vib);
    let ids: Vec<(&str, &str)> = read
        .sessions
        .iter()
        .map(|s| (&s.key.id[24..], s.store))
        .collect();
    assert_eq!(
        ids,
        [
            ("00000000000a", "unified"),
            ("00000000000d", "unified"),
            ("000000000001", "legacy")
        ]
    );
    let a = &read.sessions[0];
    let roles: Vec<(Role, &str)> = a
        .messages
        .iter()
        .map(|m| (m.role, m.text.lines().next().unwrap_or("")))
        .collect();
    assert_eq!(
        roles,
        [
            (Role::User, "Why is the tokenizer cache cold on every run?"),
            (Role::Agent, "Checking the cache path."),
            (Role::Shell, "ls ~/.cache/tok"),
            (Role::Tool, "read_file src/cache.py"),
            (Role::Diff, "/home/fixture/proj/tok/src/cache.py"),
            (Role::Agent, "Fixed it:"),
            (Role::Code, "CACHE = user_cache_dir()"),
            (Role::Agent, "The cache now persists."),
        ]
    );
    assert!(a.messages[2].text.contains("cannot access"));
    assert!(a.messages[3].text.contains("CACHE = '/tmp/tok'"));
    assert_eq!(
        a.messages[3].files,
        [std::path::Path::new("/home/fixture/proj/tok/src/cache.py")]
    );
    assert_eq!(a.messages[1].model.as_deref(), Some("devstral-2"));
    assert_eq!(a.messages[5].model.as_deref(), Some("mistral-large"));
    assert_eq!(a.branch.as_deref(), Some("cache-fix"));
    assert_eq!(a.updated.to_rfc3339(), "2026-12-05T14:20:00+00:00");
    let d = &read.sessions[1];
    assert_eq!(d.forked_from.as_ref().unwrap().id, a.key.id);
    let legacy = &read.sessions[2];
    let roles: Vec<(Role, &str)> = legacy
        .messages
        .iter()
        .map(|m| (m.role, m.text.lines().next().unwrap_or("")))
        .collect();
    assert_eq!(
        roles,
        [
            (Role::User, "Port the CLI flags to clap"),
            (Role::Agent, "Using the derive API."),
            (Role::Shell, "cargo add clap"),
            (Role::Tool, "grep getopts"),
            (Role::Agent, "Done:"),
            (Role::Code, "#[derive(Parser)]"),
        ]
    );
    assert_eq!(legacy.messages[2].text, "cargo add clap\nAdding clap v4");
    assert_eq!(legacy.messages[3].text, "grep getopts\nsrc/main.rs:3");
}

#[test]
fn vibe_honours_the_save_dir_override_in_config_toml() {
    let fx = common::Fixture::new("vib");
    let home = fx.home.path();
    std::fs::rename(home.join(".vibe/logs/session"), home.join("elsewhere")).unwrap();
    std::fs::write(
        home.join(".vibe/config.toml"),
        format!(
            "active_model = \"devstral-2\"\n\n[session_logging]\nenabled = true\nsave_dir = \"{}\"\n",
            home.join("elsewhere").display().to_string().replace('\\', "\\\\")
        ),
    )
    .unwrap();
    let adapter = registry()
        .iter()
        .find(|a| a.info().id == HarnessId::Vib)
        .unwrap();
    let found = adapter.discover(&fx.env());
    assert_eq!(found.len(), 5);
    assert!(found
        .iter()
        .all(|f| f.path.starts_with(home.join("elsewhere"))));
}
