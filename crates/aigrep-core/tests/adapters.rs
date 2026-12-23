//! Per-adapter snapshots of the sessions and warnings read from each fixture home.

mod common;

use aigrep_core::adapters::{discover, read_store, registry, Adapter, AdapterWarning, Collect};
use aigrep_core::{HarnessId, Role};
use common::Fixture;

/// Everything one adapter reads from a copy of its fixture home, the way the index reads it.
fn read_all(code: HarnessId) -> Collect {
    let fx = Fixture::new(code.code());
    let env = fx.env();
    let home = fx.home.path();
    let adapter: &dyn Adapter = *registry().iter().find(|a| a.info().id == code).unwrap();
    let mut sink = Collect::default();
    for file in discover(adapter, &env).files {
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

/// Aider ids start with 8 hex of blake3(source_path), which holds the temp home: masked.
fn aider_snapshot_settings() -> insta::Settings {
    let mut settings = insta::Settings::clone_current();
    settings.add_redaction(
        ".**.key.id",
        insta::dynamic_redaction(|value, _| {
            let id = value.as_str().unwrap();
            format!("########{}", &id[8..])
        }),
    );
    // Header times are local: the UTC values depend on the machine's zone (checked below).
    settings.add_redaction(".**.started", "[local time]");
    settings.add_redaction(".**.updated", "[local time]");
    // Under the temp home; asserted in `aider_finds_…` and `aider_parses_…`.
    settings.add_redaction("[].project", "[source_path's folder]");
    settings.add_redaction("[].messages[].files[]", "[project]/…");
    settings
}

#[test]
fn aider_sessions() {
    let read = read_all(HarnessId::Aid);
    aider_snapshot_settings().bind(|| {
        insta::assert_yaml_snapshot!("aid_sessions", read.sessions);
        insta::assert_yaml_snapshot!("aid_warnings", read.warnings);
    });
}

/// The Aider sessions of the fixture, with absolute source paths (the fixture is kept alive).
fn aider_read() -> (Fixture, Collect) {
    let fx = Fixture::new("aid");
    let env = fx.env();
    let adapter: &dyn Adapter = *registry()
        .iter()
        .find(|a| a.info().id == HarnessId::Aid)
        .unwrap();
    let mut sink = Collect::default();
    for file in discover(adapter, &env).files {
        read_store(adapter, &file, &env, &mut sink);
    }
    (fx, sink)
}

#[test]
fn aider_finds_one_session_per_header_with_content_and_synthetic_ids() {
    let (fx, read) = aider_read();
    let shop = fx.home.path().join("code/shop/.aider.chat.history.md");
    let notes = fx
        .home
        .path()
        .join("code/clients/acme/notes/.aider.chat.history.md");
    let hash = |p: &std::path::Path| {
        blake3::hash(p.to_string_lossy().as_bytes()).to_hex()[..8].to_string()
    };
    let ids: Vec<(String, bool, &std::path::Path)> = read
        .sessions
        .iter()
        .map(|s| (s.key.id.clone(), s.synthetic_id, s.source_path.as_path()))
        .collect();
    assert_eq!(
        ids,
        [
            (
                format!("{}-20261020T080509", hash(&notes)),
                true,
                notes.as_path()
            ),
            (
                format!("{}-20261102T091500-2", hash(&shop)),
                true,
                shop.as_path()
            ),
            (
                format!("{}-20261105T143012", hash(&shop)),
                true,
                shop.as_path()
            ),
            (
                format!("{}-20261107T180000", hash(&shop)),
                true,
                shop.as_path()
            ),
        ]
    );
    for s in &read.sessions {
        assert_eq!(s.project.as_deref(), s.source_path.parent());
        assert_eq!(s.store, "project");
        assert_eq!(s.branch, None);
    }
}

#[test]
fn aider_header_times_are_local() {
    use chrono::{Local, NaiveDate, TimeZone, Utc};
    let (_fx, read) = aider_read();
    let s = read
        .sessions
        .iter()
        .find(|s| s.key.id.ends_with("-20261105T143012"))
        .unwrap();
    let naive = NaiveDate::from_ymd_opt(2026, 11, 5)
        .unwrap()
        .and_hms_opt(14, 30, 12)
        .unwrap();
    let local = Local.from_local_datetime(&naive).earliest().unwrap();
    assert_eq!(s.started, local.with_timezone(&Utc));
    // Not the last session of its file: no end time is recorded.
    assert_eq!(s.updated, s.started);
}

#[test]
fn aider_parses_markdown_into_roles() {
    let (fx, read) = aider_read();
    let roles = |suffix: &str| -> Vec<(Role, String)> {
        read.sessions
            .iter()
            .find(|s| s.key.id.ends_with(suffix))
            .unwrap()
            .messages
            .iter()
            .map(|m| (m.role, m.text.lines().next().unwrap_or("").to_owned()))
            .collect()
    };
    let r = |role, text: &str| (role, text.to_owned());
    assert_eq!(
        roles("-20261102T091500-2"),
        [
            r(
                Role::Tool,
                "/home/dev/.local/bin/aider --model claude-sonnet-4-5"
            ),
            r(
                Role::User,
                "The checkout total is off by a cent when a coupon applies."
            ),
            r(
                Role::Agent,
                "I'll round once, after the coupon is applied. Here is the change:"
            ),
            r(Role::Diff, "<<<<<<< SEARCH"),
            r(Role::Agent, "A quick check of the helper:"),
            r(Role::Code, "def cents(x):"),
            r(
                Role::Tool,
                "Tokens: 2.1k sent, 180 received. Cost: $0.01 message, $0.01 session."
            ),
            r(Role::Shell, "cargo test"),
            r(
                Role::Tool,
                "Add 12 lines of output to the chat? (Y)es/(N)o [Yes]: y"
            ),
            r(Role::Agent, "The tests pass now. Run the linter too:"),
            r(Role::Code, "make lint"),
            r(Role::Tool, "Run shell command? (Y)es/(N)o [Yes]: y"),
            r(Role::Shell, "make lint"),
            r(Role::Shell, "git status"),
        ]
    );
    assert_eq!(
        roles("-20261105T143012"),
        [
            r(Role::Tool, "/home/dev/.local/bin/aider --model gpt-4.1"),
            r(Role::User, "/chat-mode ask"),
            r(Role::Tool, "Aider v0.86.2"),
            r(Role::User, "why is the checkout page slow?"),
            r(
                Role::Agent,
                "The page loads every product one query at a time. A comment in the loop says why:"
            ),
            r(Role::Code, "# Not a header: fetch each product"),
            r(
                Role::User,
                "Not a user line either? Aider's own reader treats it as one, so do we."
            ),
            r(Role::Agent, "Batch the queries instead:"),
            r(Role::Diff, "-for id in ids:"),
        ]
    );
    // The line still being written is left for the next pass.
    let last = roles("-20261107T180000");
    assert_eq!(
        last.last().unwrap(),
        &r(
            Role::Agent,
            "Added `test_coupon_rounding` to tests/test_app.py."
        )
    );

    let a = read
        .sessions
        .iter()
        .find(|s| s.key.id.ends_with("-20261102T091500-2"))
        .unwrap();
    let user = &a.messages[1];
    assert_eq!(
        user.text,
        "The checkout total is off by a cent when a coupon applies.\nCan you fix the rounding?"
    );
    let applied = &a.messages[6];
    assert_eq!(
        applied.files,
        [fx.home.path().join("code/shop").join("src/app.py")]
    );
    assert_eq!(a.messages[3].lang.as_deref(), Some("python"));
    assert_eq!(a.messages[2].model.as_deref(), Some("claude-sonnet-4-5"));
    assert_eq!(a.models, ["claude-sonnet-4-5"]);
    let b = read
        .sessions
        .iter()
        .find(|s| s.key.id.ends_with("-20261105T143012"))
        .unwrap();
    assert_eq!(b.models, ["o3", "gpt-4.1"]);
    assert!(a.messages.iter().all(|m| m.ts.is_none()));
}

#[test]
fn aider_reads_crlf_histories_like_lf_ones() {
    let (_fx, read) = aider_read();
    let notes = &read.sessions[0];
    let texts: Vec<(Role, &str)> = notes
        .messages
        .iter()
        .skip(1)
        .map(|m| (m.role, m.text.as_str()))
        .collect();
    assert_eq!(
        texts,
        [
            (Role::User, "summarise the meeting notes in notes.md"),
            (
                Role::Agent,
                "Three decisions: ship Friday, freeze the API, hire a tester."
            ),
        ]
    );
    assert!(notes.messages[0]
        .text
        .lines()
        .all(|l| !l.ends_with(' ') && !l.ends_with('\r')));
}

#[test]
fn aider_walks_the_project_roots_from_config() {
    let fx = Fixture::new("aid");
    let env = fx.env();
    let home = fx.home.path();
    let elsewhere = home.join("elsewhere/deep/proj");
    std::fs::create_dir_all(&elsewhere).unwrap();
    std::fs::write(elsewhere.join(".aider.chat.history.md"), "").unwrap();
    std::fs::write(
        fx.aigrep_home.path().join("config.toml"),
        format!(
            "theme = 'dark'\nproject_roots = ['{}', '~/code/scratch']\n",
            home.join("elsewhere").display()
        ),
    )
    .unwrap();
    let adapter: &dyn Adapter = *registry()
        .iter()
        .find(|a| a.info().id == HarnessId::Aid)
        .unwrap();
    let found: Vec<_> = discover(adapter, &env)
        .files
        .into_iter()
        .map(|f| f.path.strip_prefix(home).unwrap().to_path_buf())
        .collect();
    assert_eq!(
        found,
        [
            std::path::PathBuf::from("elsewhere/deep/proj/.aider.chat.history.md"),
            std::path::PathBuf::from("code/scratch/.aider.chat.history.md"),
        ]
    );
}

#[test]
fn aider_resume_restores_the_whole_file_from_the_project() {
    let info = registry()
        .iter()
        .find(|a| a.info().id == HarnessId::Aid)
        .unwrap()
        .info();
    assert_eq!(info.support, aigrep_core::Support::Partial);
    match &info.stores[0].resume {
        aigrep_core::ResumeSpec::Command {
            template,
            from_project,
        } => {
            assert_eq!(
                *template,
                "aider --restore-chat-history --chat-history-file {source_path}"
            );
            assert!(*from_project);
        }
        other => panic!("{other:?}"),
    }
}

fn ids_by_store(read: &Collect) -> Vec<(&str, &str)> {
    read.sessions
        .iter()
        .map(|s| (s.key.id.as_str(), s.store))
        .collect()
}

#[test]
fn cline_sessions() {
    let read = read_all(HarnessId::Cln);
    insta::assert_yaml_snapshot!("cln_sessions", read.sessions);
    insta::assert_yaml_snapshot!("cln_warnings", read.warnings);
}

#[test]
fn cline_reads_the_editor_data_and_sdk_stores_on_every_os_path() {
    let read = read_all(HarnessId::Cln);
    assert_eq!(
        ids_by_store(&read),
        [
            // editor globalStorage, by editor: Linux (VS Code), macOS (Cursor), Windows
            // (VSCodium, malformed)
            ("1764500000000", "editor"),
            ("1764500600000", "editor"),
            ("1764501200000", "editor"),
            ("1764500600000", "data"),
            ("1764502400000_ab12c", "sdk"),
            ("1764502400000_ab12c__explorer", "sdk"),
            ("1764503000000_cd34e", "sdk"),
        ]
    );
    let warnings = format!("{:?}", read.warnings);
    assert!(warnings.contains("ui_messages.json"), "{warnings}");
    assert!(
        warnings.contains("1764503600000_ef56g.messages.json"),
        "{warnings}"
    );
    assert!(warnings.contains("UnknownSchema"), "{warnings}");
}

#[test]
fn cline_legacy_tasks_map_ui_messages_to_one_role_each() {
    let read = read_all(HarnessId::Cln);
    let s = read
        .sessions
        .iter()
        .find(|s| s.key.id == "1764500000000")
        .unwrap();
    let roles: Vec<(Role, &str)> = s
        .messages
        .iter()
        .map(|m| (m.role, m.text.lines().next().unwrap_or("")))
        .collect();
    assert_eq!(
        roles,
        [
            (Role::User, "Why does the api client time out?"),
            (Role::Agent, "The socket has no keepalive."),
            (Role::Code, "agent.keepAlive = true;"),
            (Role::Agent, "That keeps it open."),
            (Role::Tool, "readFile /home/user/proj/api/src/api.ts"),
            (Role::Diff, "/home/user/proj/api/src/api.ts"),
            (Role::Shell, "npm test"),
            (Role::Agent, "Also raise the timeout?"),
            (Role::User, "no, keepalive is enough"),
            (Role::Agent, "Keepalive is on and the tests pass."),
        ]
    );
    assert_eq!(s.messages[6].text, "npm test\n12 passing");
    assert_eq!(
        s.project.as_deref(),
        Some(std::path::Path::new("/home/user/proj/api"))
    );
    assert_eq!(s.branch.as_deref(), Some("fix/timeouts"));
    assert_eq!(s.models, ["claude-sonnet-5", "gpt-5.5"]);
    assert_eq!(
        s.title.as_deref(),
        Some("Why does the api client time out?")
    );
}

#[test]
fn cline_sdk_sessions_resume_and_record_imports_and_subagents() {
    let read = read_all(HarnessId::Cln);
    let info = registry()
        .iter()
        .find(|a| a.info().id == HarnessId::Cln)
        .unwrap()
        .info();
    let resumable: Vec<&str> = info
        .stores
        .iter()
        .filter(|s| matches!(s.resume, aigrep_core::ResumeSpec::Command { .. }))
        .map(|s| s.id)
        .collect();
    assert_eq!(resumable, ["sdk"]);

    let main = read
        .sessions
        .iter()
        .find(|s| s.key.id == "1764502400000_ab12c")
        .unwrap();
    let roles: Vec<(Role, &str)> = main
        .messages
        .iter()
        .map(|m| (m.role, m.text.lines().next().unwrap_or("")))
        .collect();
    assert_eq!(
        roles,
        [
            (Role::User, "Cache the build output"),
            (Role::Agent, "Checking the build first."),
            (Role::Shell, "npm run build"),
            (Role::Diff, "*** Begin Patch"),
            (Role::Tool, "read_files /home/user/proj/web/cache.mjs"),
            (Role::Agent, "The build is cached now."),
        ]
    );
    assert_eq!(main.messages[2].text, "npm run build\nbuilt in 41s");
    assert_eq!(main.branch.as_deref(), Some("feat/cache"));
    assert_eq!(main.title.as_deref(), Some("Cache the build"));

    let sub = read
        .sessions
        .iter()
        .find(|s| s.key.id.ends_with("__explorer"))
        .unwrap();
    assert_eq!(sub.kind, aigrep_core::SessionKind::Subagent);
    assert_eq!(sub.parent.as_ref().unwrap().id, "1764502400000_ab12c");

    let imported = read
        .sessions
        .iter()
        .find(|s| s.key.id == "1764503000000_cd34e")
        .unwrap();
    assert_eq!(
        imported.imported_from,
        Some(aigrep_core::SessionKey {
            harness: HarnessId::Cla,
            id: "11111111-1111-4111-8111-111111111111".into()
        })
    );
}

#[test]
fn kilo_code_sessions() {
    let read = read_all(HarnessId::Kil);
    insta::assert_yaml_snapshot!("kil_sessions", read.sessions);
    insta::assert_yaml_snapshot!("kil_warnings", read.warnings);
}

#[test]
fn kilo_code_reads_the_database_and_the_legacy_extension_tasks() {
    let read = read_all(HarnessId::Kil);
    assert_eq!(
        ids_by_store(&read),
        [
            ("ses_K1", "db"),
            ("ses_K2", "db"),
            ("1764400000000", "legacy"),
        ]
    );
    let k1 = &read.sessions[0];
    let roles: Vec<(Role, &str)> = k1
        .messages
        .iter()
        .map(|m| (m.role, m.text.lines().next().unwrap_or("")))
        .collect();
    assert_eq!(
        roles,
        [
            (Role::User, "Export invoices as PDF"),
            (Role::Shell, "npm i pdfkit"),
            (Role::Diff, "/home/user/proj/invoices/src/export.ts"),
            (Role::Agent, "Invoices now export as PDF via pdfkit."),
        ]
    );
    assert_eq!(read.sessions[1].parent.as_ref().unwrap().id, "ses_K1");
    let legacy = &read.sessions[2];
    let roles: Vec<Role> = legacy.messages.iter().map(|m| m.role).collect();
    assert_eq!(roles, [Role::User, Role::Diff, Role::Shell, Role::Agent]);
    assert_eq!(
        legacy.project.as_deref(),
        Some(std::path::Path::new("/home/user/proj/invoices"))
    );
    let info = registry()
        .iter()
        .find(|a| a.info().id == HarnessId::Kil)
        .unwrap()
        .info();
    let resumable: Vec<&str> = info
        .stores
        .iter()
        .filter(|s| matches!(s.resume, aigrep_core::ResumeSpec::Command { .. }))
        .map(|s| s.id)
        .collect();
    assert_eq!(resumable, ["db"]);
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
    let found = discover(*adapter, &fx.env()).files;
    assert_eq!(found.len(), 5);
    assert!(found
        .iter()
        .all(|f| f.path.starts_with(home.join("elsewhere"))));
}

fn session<'a>(read: &'a Collect, id_suffix: &str) -> &'a aigrep_core::Session {
    read.sessions
        .iter()
        .find(|s| s.key.id.ends_with(id_suffix))
        .unwrap_or_else(|| panic!("no session ending in {id_suffix}"))
}

fn roles(s: &aigrep_core::Session) -> Vec<(Role, &str)> {
    s.messages
        .iter()
        .map(|m| (m.role, m.text.lines().next().unwrap_or("")))
        .collect()
}

#[test]
fn copilot_cli_sessions() {
    let read = read_all(HarnessId::Cpc);
    insta::assert_yaml_snapshot!("cpc_sessions", read.sessions);
    insta::assert_yaml_snapshot!("cpc_warnings", read.warnings);
}

#[test]
fn copilot_cli_reads_session_folders_and_the_legacy_xdg_store() {
    let read = read_all(HarnessId::Cpc);
    let mut ids: Vec<(&str, &str)> = read
        .sessions
        .iter()
        .map(|s| (&s.key.id[34..], s.store))
        .collect();
    ids.sort();
    assert_eq!(
        ids,
        [
            ("0a", "session-state"),
            ("0b", "session-state"),
            ("0c", "session-state"),
            ("0d", "xdg")
        ]
    );
    let a = session(&read, "0a");
    assert_eq!(
        roles(a),
        [
            (Role::User, "Why do the flaky webhook retries pile up?"),
            (Role::Agent, "Retries run without jitter:"),
            (Role::Code, "await sleep(backoff(attempt));"),
            (Role::Agent, "Add jitter."),
        ]
    );
    assert_eq!(a.title.as_deref(), Some("Webhook retries"));
    assert_eq!(a.branch.as_deref(), Some("main"));
    assert_eq!(
        a.project.as_deref(),
        Some(std::path::Path::new("/tmp/shop"))
    );
}

#[test]
fn copilot_cli_joins_tool_calls_with_their_results() {
    let read = read_all(HarnessId::Cpc);
    let b = session(&read, "0b");
    assert_eq!(
        roles(b),
        [
            (Role::User, "Run the tax tests and fix the rounding"),
            (Role::Shell, "npm test -- tax"),
            (Role::Diff, "--- a/src/tax.ts"),
            (Role::Tool, "view /tmp/shop/README.md"),
            (Role::Agent, "Rounding now uses half-up, tests pass."),
        ]
    );
    assert!(b.messages[1].text.contains("1 failing: rounds 0.005 down"));
    assert!(b.messages[1].text.contains("exit 1"));
    assert_eq!(
        b.messages[2].files,
        [std::path::PathBuf::from("/tmp/shop/src/tax.ts")]
    );
    assert!(b.messages[3].text.contains("no such file README.md"));
    assert_eq!(b.models, ["gpt-5.5", "claude-sonnet-4.6"]);
    assert_eq!(b.title.as_deref(), Some("Tax rounding"));
    // workspace.yaml has no cwd/branch here: the latest context change wins.
    assert_eq!(
        b.project.as_deref(),
        Some(std::path::Path::new("/tmp/shop/api"))
    );
    assert_eq!(b.branch.as_deref(), Some("feat/tax-2"));
}

#[test]
fn qwen_code_sessions() {
    let read = read_all(HarnessId::Qwn);
    insta::assert_yaml_snapshot!("qwn_sessions", read.sessions);
    insta::assert_yaml_snapshot!("qwn_warnings", read.warnings);
}

#[test]
fn qwen_code_maps_records_to_one_role_each() {
    let read = read_all(HarnessId::Qwn);
    let a = session(&read, "01");
    assert_eq!(
        roles(a),
        [
            (Role::User, "Why does the parser choke on nested quotes?"),
            (Role::Agent, "The tokenizer ends a string at any quote:"),
            (Role::Code, "if c == '\"' && !escaped { end(); }"),
            (Role::Agent, "Track escapes."),
            (Role::Shell, "cargo test parser"),
            (Role::Diff, "Index: lex.rs"),
            (Role::Tool, "read_file /work/demo/README.md"),
        ]
    );
    assert!(a.messages[4].text.contains("nested_quotes ... FAILED"));
    assert!(a.messages[4].text.contains("[exit 101]"));
    assert_eq!(
        a.messages[5].files,
        [std::path::PathBuf::from("/work/demo/src/lex.rs")]
    );
    assert!(a.messages[6].text.contains("demo parser"));
    assert!(!a
        .messages
        .iter()
        .any(|m| m.text.contains("thinking about escapes")));
    assert_eq!(a.models, ["qwen3-coder-plus", "qwen3-max"]);
    assert_eq!(a.branch.as_deref(), Some("main"));
    assert_eq!(
        a.project.as_deref(),
        Some(std::path::Path::new("/work/demo"))
    );
}

#[test]
fn qwen_code_recovers_glued_records_and_reads_archived_sessions() {
    let read = read_all(HarnessId::Qwn);
    let mut ids: Vec<(&str, &str)> = read
        .sessions
        .iter()
        .map(|s| (&s.key.id[34..], s.store))
        .collect();
    ids.sort();
    assert_eq!(ids, [("01", "chats"), ("02", "chats"), ("03", "archive")]);
    let b = session(&read, "02");
    assert_eq!(
        roles(b),
        [
            (Role::User, "Where is the legacy CSV importer wired in?"),
            (Role::User, "Then drop the legacy CSV importer"),
            (Role::Agent, "Removed the importer module."),
        ]
    );
    assert_eq!(b.title.as_deref(), Some("Legacy CSV importer"));
    assert_eq!(b.branch, None);
    let c = session(&read, "03");
    assert_eq!(
        c.project.as_deref(),
        Some(std::path::Path::new("C:\\work\\demo"))
    );
}

#[test]
fn grok_build_sessions() {
    let read = read_all(HarnessId::Grk);
    insta::assert_yaml_snapshot!("grk_sessions", read.sessions);
    insta::assert_yaml_snapshot!("grk_warnings", read.warnings);
}

#[test]
fn grok_build_joins_acp_chunks_and_tool_calls() {
    let read = read_all(HarnessId::Grk);
    let a = session(&read, "0a");
    assert_eq!(
        roles(a),
        [
            (Role::User, "Why does slugify drop unicode letters?"),
            (Role::Agent, "It strips non-ASCII:"),
            (Role::Code, "s.retain(|c| c.is_ascii());"),
            (Role::Agent, "Use unicode-normalization."),
            (Role::Shell, "cargo test slug"),
            (Role::Diff, "/tmp/demo/src/slug.rs"),
            (Role::Tool, "Read Cargo.toml"),
            (Role::Agent, "Done."),
        ]
    );
    assert!(a.messages[4].text.contains("slug_unicode ... FAILED"));
    assert!(a.messages[4].text.contains("[exit 101]"));
    assert!(a.messages[5].text.contains("+let s = s.nfkd()"));
    assert_eq!(
        a.messages[5].files,
        [std::path::PathBuf::from("/tmp/demo/src/slug.rs")]
    );
    assert_eq!(
        a.messages[6].files,
        [std::path::PathBuf::from("/tmp/demo/Cargo.toml")]
    );
    assert!(!a
        .messages
        .iter()
        .any(|m| m.text.contains("secret reasoning")));
    assert_eq!(a.title.as_deref(), Some("Fix the slugify unicode bug"));
    assert_eq!(a.branch.as_deref(), Some("main"));
    assert_eq!(a.models, ["grok-build"]);
}

#[test]
fn grok_build_projects_subagents_and_layout_warnings() {
    let read = read_all(HarnessId::Grk);
    let mut ids: Vec<&str> = read.sessions.iter().map(|s| &s.key.id[34..]).collect();
    ids.sort();
    assert_eq!(ids, ["0a", "0b", "0c", "0e"]);
    let b = session(&read, "0b");
    assert_eq!(
        b.project.as_deref(),
        Some(std::path::Path::new("/nonexistent/old-repo"))
    );
    let c = session(&read, "0c");
    assert_eq!(c.kind, aigrep_core::SessionKind::Subagent);
    assert!(c.parent.as_ref().unwrap().id.ends_with("0a"));
    assert!(c.resume_off.is_some());
    let e = session(&read, "0e");
    assert_eq!(
        e.project.as_deref(),
        Some(std::path::Path::new("C:\\work\\app"))
    );
    let schema: Vec<&str> = read
        .warnings
        .iter()
        .filter_map(|w| match w {
            AdapterWarning::UnknownSchema { version } => Some(version.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        schema,
        [
            "unknown session files: mystery_v3.bin",
            "session without updates.jsonl"
        ]
    );
}

#[test]
fn store_roots_follow_their_home_variables() {
    for (code, var, dir, sessions) in [
        (HarnessId::Cpc, "COPILOT_HOME", ".copilot", 3), // the XDG fallback is not searched
        (HarnessId::Grk, "GROK_HOME", ".grok", 4),
        (HarnessId::Qwn, "QWEN_HOME", ".qwen", 3),
        (HarnessId::Qwn, "QWEN_RUNTIME_DIR", ".qwen", 3),
    ] {
        let fx = common::Fixture::new(code.code());
        let elsewhere = tempfile::TempDir::new().unwrap();
        let env = aigrep_core::Env::new(
            elsewhere.path().to_path_buf(),
            elsewhere.path().join("data"),
            [(
                var.to_string(),
                fx.home.path().join(dir).display().to_string(),
            )],
        );
        let adapter = *registry().iter().find(|a| a.info().id == code).unwrap();
        let mut sink = Collect::default();
        for file in discover(adapter, &env).files {
            read_store(adapter, &file, &env, &mut sink);
        }
        assert_eq!(sink.sessions.len(), sessions, "{var}");
    }
}

#[test]
fn zed_sessions() {
    let read = read_all(HarnessId::Zed);
    insta::assert_yaml_snapshot!("zed_sessions", read.sessions);
    insta::assert_yaml_snapshot!("zed_warnings", read.warnings);
}

#[test]
fn zed_decodes_zstd_and_json_rows_into_one_role_each() {
    let read = read_all(HarnessId::Zed);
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
            (Role::User, "Why does the websocket reconnect loop spin?"),
            (Role::Agent, "Let me run the tests first."),
            (Role::Shell, "cargo test ws"),
            (Role::Tool, "read_file chat/src/ws.rs"),
            (Role::Diff, "chat/src/ws.rs"),
            (Role::Agent, "Added a backoff:"),
            (Role::Code, "sleep(backoff(attempt));"),
            (Role::Agent, "That stops the spin."),
            (Role::User, "Thanks, ship it"),
        ]
    );
    // folder_paths_order puts the second recorded folder first.
    assert_eq!(
        main.project.as_deref(),
        Some(std::path::Path::new("/home/user/proj/chat-docs"))
    );
    assert_eq!(main.branch.as_deref(), Some("fix/reconnect"));
    assert_eq!(main.models, ["claude-sonnet-5"]);
    assert!(main.messages.iter().all(|m| m.ts.is_none()));

    let project = |prefix: &str| {
        let s = read.sessions.iter().find(|s| s.key.id.starts_with(prefix));
        s.unwrap().project.clone()
    };
    // A row from before folder_paths: the project snapshot's worktree.
    assert_eq!(project("3333"), Some("/home/user/proj/docs".into()));
    // Nothing recorded: no project, never a guess.
    assert_eq!(project("4444"), None);

    let sub = read.sessions.iter().find(|s| s.key.id.starts_with("2222"));
    let sub = sub.unwrap();
    assert_eq!(sub.kind, aigrep_core::SessionKind::Subagent);
    assert_eq!(sub.parent.as_ref().unwrap().id, main.key.id);
}

#[test]
fn zed_has_no_resume_and_says_why() {
    let adapter = registry()
        .iter()
        .find(|a| a.info().id == HarnessId::Zed)
        .unwrap();
    for store in adapter.info().stores {
        assert!(matches!(
            store.resume,
            aigrep_core::ResumeSpec::Unavailable { reason } if reason.contains("Zed")
        ));
    }
}

#[test]
fn goose_sessions() {
    let read = read_all(HarnessId::Gse);
    insta::assert_yaml_snapshot!("gse_sessions", read.sessions);
    insta::assert_yaml_snapshot!("gse_warnings", read.warnings);
}

#[test]
fn goose_pairs_tool_requests_with_their_responses() {
    let read = read_all(HarnessId::Gse);
    let one = |id: &str| read.sessions.iter().find(|s| s.key.id == id).unwrap();
    let roles = |id: &str| -> Vec<(Role, String)> {
        one(id)
            .messages
            .iter()
            .map(|m| (m.role, m.text.clone()))
            .collect()
    };
    let s = |r: Role, t: &str| (r, t.to_owned());
    assert_eq!(
        roles("20251101_1"),
        [
            s(Role::User, "Why does pagination skip the last page?"),
            s(Role::Agent, "Let me run the tests."),
            s(Role::Shell, "cargo test page\ntest page::last ... FAILED"),
            s(
                Role::Diff,
                "/home/user/proj/api/src/page.rs\n-n / size\n+n.div_ceil(size)\nedited"
            ),
            s(
                Role::Code,
                "/home/user/proj/api/tests/page.rs\n#[test] fn last_page() {}\nwritten"
            ),
            s(Role::Agent, "Fixed with a ceiling division:"),
            s(Role::Code, "n.div_ceil(size)"),
        ]
    );
    assert_eq!(
        roles("20251101_2"),
        [
            s(Role::User, "Rename load_cfg to load_config"),
            s(
                Role::Diff,
                "/home/user/proj/old/src/cfg.rs\n-fn load_cfg\n+fn load_config\nok"
            ),
            s(
                Role::Tool,
                "text_editor view /home/user/proj/old/src/main.rs\nfn main() { load_cfg() }"
            ),
            s(
                Role::Tool,
                "linear__search config loader\nLIN-42 config loader"
            ),
        ]
    );
    let a = one("20251101_1");
    assert_eq!(a.models, ["claude-sonnet-5-20261001"]);
    assert_eq!(a.title.as_deref(), Some("Fix pagination"));
    assert_eq!(a.branch, None);
    assert_eq!(
        one("20251101_2").title.as_deref(),
        Some("Rename the config loader")
    );
    assert_eq!(one("20251101_2").models, ["gpt-5.5"]);
    let sub = one("20251101_3");
    assert_eq!(sub.kind, aigrep_core::SessionKind::Subagent);
    assert_eq!(sub.parent.as_ref().unwrap().id, "20251101_1");
    assert!(read.sessions.iter().all(|s| s.key.id != "20251101_4"));
}

#[test]
fn goose_reads_the_database_and_the_legacy_jsonl_beside_it() {
    let read = read_all(HarnessId::Gse);
    let ids: Vec<(&str, &str)> = read
        .sessions
        .iter()
        .map(|s| (s.key.id.as_str(), s.store))
        .collect();
    assert_eq!(
        ids,
        [
            ("20250325_200615", "db"),
            ("20251101_1", "db"),
            ("20251101_2", "db"),
            ("20251101_3", "db"),
            ("20250320_101500", "legacy"),
            ("20250325_200615", "legacy"),
        ]
    );
    let legacy = read
        .sessions
        .iter()
        .find(|s| s.key.id == "20250320_101500")
        .unwrap();
    assert_eq!(legacy.project, None);
    assert_eq!(legacy.title.as_deref(), Some("Draft release notes"));
}

#[test]
fn devin_sessions() {
    let read = read_all(HarnessId::Dvn);
    insta::assert_yaml_snapshot!("dvn_sessions", read.sessions);
    insta::assert_yaml_snapshot!("dvn_warnings", read.warnings);
}

#[test]
fn devin_reads_the_main_chain_with_tool_results_attached() {
    let read = read_all(HarnessId::Dvn);
    let ids: Vec<&str> = read.sessions.iter().map(|s| s.key.id.as_str()).collect();
    // calm-heron is hidden; the Cascade .pb store is never read.
    assert_eq!(ids, ["brisk-otter", "quiet-lynx"]);
    let roles = |id: &str| -> Vec<(Role, String)> {
        let s = read.sessions.iter().find(|s| s.key.id == id).unwrap();
        s.messages
            .iter()
            .map(|m| (m.role, m.text.clone()))
            .collect()
    };
    let s = |r: Role, t: &str| (r, t.to_owned());
    assert_eq!(
        roles("brisk-otter"),
        [
            s(Role::User, "Invoice totals are off by a cent, fix the rounding"),
            s(Role::Agent, "Running the invoice tests."),
            s(Role::Shell, "cargo test invoice\ntest invoice::total ... FAILED"),
            s(
                Role::Diff,
                "/home/user/proj/billing/src/invoice.rs\n-lines.map(round).sum()\n+round(lines.sum())\nEdited src/invoice.rs"
            ),
            s(Role::Agent, "Round once at the end:"),
            s(Role::Code, "round(lines.sum())"),
        ]
    );
    assert_eq!(
        roles("quiet-lynx"),
        [
            s(Role::User, "Plan the web signup page"),
            s(Role::Agent, "Plan: a form, then validation."),
            s(
                Role::Tool,
                "read_file /home/user/proj/web/src/signup.tsx\nexport function Signup() {}"
            ),
        ]
    );
    let lynx = read.sessions.iter().find(|s| s.key.id == "quiet-lynx");
    assert_eq!(
        lynx.unwrap().project.as_deref(),
        Some(std::path::Path::new("/home/user/proj/web"))
    );
}

#[test]
fn copilot_vscode_sessions() {
    let read = read_all(HarnessId::Cpv);
    insta::assert_yaml_snapshot!("cpv_sessions", read.sessions);
    insta::assert_yaml_snapshot!("cpv_warnings", read.warnings);
}

#[test]
fn copilot_vscode_reads_every_user_data_dir_and_store_generation() {
    use std::path::Path;
    let read = read_all(HarnessId::Cpv);
    let found: Vec<(&str, &str, Option<&Path>, Option<&str>)> = read
        .sessions
        .iter()
        .map(|s| {
            (
                &s.key.id[33..],
                s.store,
                s.project.as_deref(),
                s.title.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        found,
        [
            // Linux Stable, .jsonl mutation logs (G: unknown version, I: empty, both skipped)
            (
                "001",
                "workspace",
                Some(Path::new("/home/dev/code/shop")),
                Some("Checkout flake fix")
            ),
            (
                "006",
                "workspace",
                Some(Path::new("/home/dev/code/shop")),
                Some("Stale index title")
            ),
            (
                "008",
                "workspace",
                Some(Path::new("/home/dev/code/shop")),
                Some("Basket totals")
            ),
            // WSL remote folder: the remote path
            (
                "002",
                "workspace",
                Some(Path::new("/home/dev/code/api")),
                None
            ),
            // Windows: empty window (index title in the global state.vscdb), then transferred
            ("004", "global", None, Some("Regex for semver")),
            (
                "005",
                "global",
                Some(Path::new("c:/Users/dev/code/migrate")),
                None
            ),
            // macOS Insiders, legacy .json in a .code-workspace
            (
                "003",
                "workspace",
                Some(Path::new("/Users/dev/code/monorepo")),
                Some("Monorepo packages")
            ),
        ]
    );
}

#[test]
fn copilot_vscode_replays_the_mutation_log_into_one_role_per_message() {
    let read = read_all(HarnessId::Cpv);
    let a = read
        .sessions
        .iter()
        .find(|s| s.key.id.ends_with("001"))
        .unwrap();
    let roles: Vec<(Role, &str)> = a
        .messages
        .iter()
        .map(|m| (m.role, m.text.lines().next().unwrap_or("")))
        .collect();
    assert_eq!(
        roles,
        [
            (Role::User, "Why is the checkout test flaky?"),
            (Role::Agent, "Looking at the test timing."),
            (
                Role::Agent,
                "The test races the payment mock. checkout.rs awaits nothing:"
            ),
            (Role::Code, "mock.await_ready().await;"),
            (Role::Agent, "Add that line."),
            (Role::User, "Apply it and run the tests"),
            (Role::Tool, "copilot_readFile Reading checkout.rs"),
            (Role::Diff, "/home/dev/code/shop/tests/checkout.rs"),
            (Role::Shell, "cargo test checkout"),
            (Role::Agent, "All green now."),
            (Role::User, "Thanks, commit it"),
            (Role::Agent, "Committed."),
        ]
    );
    assert_eq!(a.branch.as_deref(), Some("fix/flaky-checkout"));
    assert_eq!(a.models, ["copilot/gpt-5.5", "copilot/claude-sonnet-5"]);
    let f = read
        .sessions
        .iter()
        .find(|s| s.key.id.ends_with("006"))
        .unwrap();
    assert_eq!(f.messages[0].text, "Rename the cart module");
}

#[test]
fn cursor_sessions() {
    let read = read_all(HarnessId::Cur);
    insta::assert_yaml_snapshot!("cur_sessions", read.sessions);
    insta::assert_yaml_snapshot!("cur_warnings", read.warnings);
}

#[test]
fn cursor_maps_transcripts_to_projects_and_only_cli_sessions_resume() {
    use std::path::Path;
    let read = read_all(HarnessId::Cur);
    let found: Vec<(&str, &str, Option<&Path>, Option<&str>)> = read
        .sessions
        .iter()
        .map(|s| {
            (
                &s.key.id[33..],
                s.store,
                s.project.as_deref(),
                s.title.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        found,
        [
            // IDE transcripts: project from the workspace mapping, else the folder slug
            (
                "003",
                "ide",
                Some(Path::new("/home/dev/code/api")),
                Some("Orders pagination")
            ),
            ("001", "ide", None, None),
            (
                "001",
                "ide",
                Some(Path::new("/home/dev/code/mobile-app")),
                Some("Offline queue drops")
            ),
            (
                "002",
                "ide",
                Some(Path::new("/home/dev/code/mobile-app")),
                None
            ),
            (
                "001",
                "ide",
                Some(Path::new("/home/dev/code/mobile-app")),
                None
            ),
            ("004", "ide", None, None),
            // The CLI store
            (
                "001",
                "cli",
                Some(Path::new("/home/dev/code/cli-tool")),
                Some("Verbose flag")
            ),
        ]
    );
    let resumable = |store: &str| {
        let info = registry()
            .iter()
            .find(|a| a.info().id == HarnessId::Cur)
            .unwrap()
            .info();
        let desc = info.stores.iter().find(|d| d.id == store).unwrap();
        matches!(desc.resume, aigrep_core::ResumeSpec::Command { .. })
    };
    assert!(resumable("cli"));
    assert!(!resumable("ide"));
}

#[test]
fn cursor_transcripts_and_cli_store_give_one_role_per_message() {
    let read = read_all(HarnessId::Cur);
    let roles = |s: &aigrep_core::Session| -> Vec<(Role, String)> {
        s.messages
            .iter()
            .map(|m| (m.role, m.text.lines().next().unwrap_or("").to_owned()))
            .collect()
    };
    let c1 = read
        .sessions
        .iter()
        .find(|s| s.key.id.ends_with("0001") && s.key.id.starts_with("c000"))
        .unwrap();
    let want = |v: &[(Role, &str)]| -> Vec<(Role, String)> {
        v.iter().map(|(r, t)| (*r, t.to_string())).collect()
    };
    assert_eq!(
        roles(c1),
        want(&[
            (Role::User, "Why does the offline queue drop writes?"),
            (Role::Agent, "Let me read the queue."),
            (Role::Tool, "read_file src/queue.ts"),
            (Role::Agent, "It never persists before flush:"),
            (Role::Code, "await store.persist(queue);"),
            (Role::Diff, "src/queue.ts"),
            (Role::Shell, "npm test -- queue"),
            (Role::User, "Thanks"),
            (Role::Agent, "Glad it works."),
        ])
    );
    assert_eq!(c1.models, ["claude-4.5-sonnet-thinking"]);
    // The prompt's own <timestamp> (UTC-8) when the composer header has none.
    assert_eq!(
        c1.messages[7].ts.unwrap().to_rfc3339(),
        "2025-11-30T11:01:00+00:00"
    );
    let sub = read
        .sessions
        .iter()
        .find(|s| s.key.id.starts_with("5000"))
        .unwrap();
    assert_eq!(sub.kind, aigrep_core::SessionKind::Subagent);
    assert!(sub.parent.as_ref().unwrap().id.ends_with("0002"));
    let cli = read.sessions.iter().find(|s| s.store == "cli").unwrap();
    assert_eq!(
        roles(cli),
        want(&[
            (Role::User, "Add a --verbose flag"),
            (Role::Agent, "Flags live in cli.rs."),
            (Role::Agent, "Adding it."),
            (Role::Shell, "cargo build"),
            (Role::Agent, "Done: `--verbose` prints each step."),
        ])
    );
    assert_eq!(cli.messages[3].text, "cargo build\nFinished dev profile");
    assert_eq!(cli.models, ["gpt-5.5"]);
}

#[test]
fn antigravity_sessions() {
    let read = read_all(HarnessId::Agy);
    insta::assert_yaml_snapshot!("agy_sessions", read.sessions);
    insta::assert_yaml_snapshot!("agy_warnings", read.warnings);
}

#[test]
fn antigravity_prefers_transcripts_then_the_step_database_and_counts_encrypted_files() {
    let read = read_all(HarnessId::Agy);
    let ids: Vec<(&str, &str, &str)> = read
        .sessions
        .iter()
        .map(|s| {
            let text = s.messages.first().map_or("", |m| m.text.as_str());
            (&s.key.id[33..], s.store, text)
        })
        .collect();
    assert_eq!(
        ids,
        [
            ("00a", "cli", "Why does the tile cache miss on zoom?"),
            ("00b", "cli", "Add a retry to the geocoder client"),
            ("00d", "app", "Summarise the routing ADR"),
        ]
    );
    // e (app) and f (legacy IDE) exist only as encrypted .pb files.
    let encrypted: u32 = read
        .warnings
        .iter()
        .map(|w| match w {
            AdapterWarning::Encrypted { count } => *count,
            _ => 0,
        })
        .sum();
    assert_eq!(encrypted, 2);
}

#[test]
fn antigravity_reads_roles_and_project_from_transcript_and_protobuf_steps() {
    let read = read_all(HarnessId::Agy);
    let roles = |id: &str| -> Vec<(Role, String)> {
        let s = read
            .sessions
            .iter()
            .find(|s| s.key.id.ends_with(id))
            .unwrap();
        s.messages
            .iter()
            .map(|m| (m.role, m.text.lines().next().unwrap_or("").to_owned()))
            .collect()
    };
    let a = roles("00a");
    let a: Vec<(Role, &str)> = a.iter().map(|(r, t)| (*r, t.as_str())).collect();
    assert_eq!(
        a,
        [
            (Role::User, "Why does the tile cache miss on zoom?"),
            (Role::Agent, "The key ignores the zoom level. Include it:"),
            (Role::Code, "let key = (x, y, zoom);"),
            (Role::Agent, "Then rerun the tests."),
            (Role::Shell, "cargo test tile_cache"),
            (Role::Diff, "/home/user/proj/maps/src/cache.rs"),
            (Role::Tool, "view_file /home/user/proj/maps/src/lib.rs"),
            (Role::Tool, "test tile_cache ... ok"),
            (Role::Agent, "Fixed: zoom is part of the cache key."),
        ]
    );
    let b = roles("00b");
    let b: Vec<(Role, &str)> = b.iter().map(|(r, t)| (*r, t.as_str())).collect();
    assert_eq!(
        b,
        [
            (Role::User, "Add a retry to the geocoder client"),
            (Role::Agent, "Wrapping the call in a backoff loop:"),
            (Role::Code, "retry(3, || geocode(q))"),
            (Role::Tool, "run_command cargo test geocoder"),
            (Role::Agent, "Done: the geocoder retries three times."),
        ]
    );
    let project = |id: &str| {
        read.sessions
            .iter()
            .find(|s| s.key.id.ends_with(id))
            .unwrap()
            .project
            .clone()
    };
    assert_eq!(project("00a"), Some("/home/user/proj/maps".into()));
    assert_eq!(project("00b"), Some("/home/user/proj/geo".into()));
    let app = read.sessions.iter().find(|s| s.store == "app").unwrap();
    assert_eq!(app.project, None);
}

/// Kiro IDE 0.x workspace sessions record no time: they take the file's mtime, which a fixture
/// copy resets. Pinned so the snapshot is stable.
fn kiro() -> Collect {
    let mut read = read_all(HarnessId::Kir);
    let pinned = chrono::DateTime::<chrono::Utc>::UNIX_EPOCH;
    for s in &mut read.sessions {
        if s.source_path
            .to_string_lossy()
            .contains("workspace-sessions")
        {
            s.started = pinned;
            s.updated = pinned;
        }
    }
    read
}

#[test]
fn kiro_sessions() {
    let read = kiro();
    insta::assert_yaml_snapshot!("kir_sessions", read.sessions);
    insta::assert_yaml_snapshot!("kir_warnings", read.warnings);
}

#[test]
fn kiro_reads_every_store_generation_as_one_adapter() {
    let read = kiro();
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
            (
                "k3000000-0000-4000-8000-000000000001",
                "v3",
                "Why is the login test flaky?"
            ),
            (
                "exec-sub-1",
                "v3",
                "Find every place the session cookie is read"
            ),
            (
                "c2000000-0000-4000-8000-000000000002",
                "cli2",
                "Bump node to 24 in CI"
            ),
            (
                "e1000000-0000-4000-8000-000000000004",
                "cli1",
                "Explain the backup script"
            ),
            (
                "d2000000-0000-4000-8000-000000000003",
                "cli-db",
                "Why does the cron job run twice?"
            ),
            ("f00dfeed0001", "ide", "Add dark mode to the settings page"),
            (
                "a0000000-0000-4000-8000-000000000005",
                "ide",
                "Draft a spec for CSV export"
            ),
        ]
    );
    let sub = &read.sessions[1];
    assert_eq!(sub.kind, aigrep_core::SessionKind::Subagent);
    assert_eq!(sub.parent.as_ref().unwrap().id, read.sessions[0].key.id);
    assert_eq!(sub.project, read.sessions[0].project);
    let project = |i: usize| read.sessions[i].project.clone();
    assert_eq!(project(0), Some("/home/user/proj/auth".into()));
    assert_eq!(project(2), Some("/home/user/proj/web".into()));
    assert_eq!(project(3), Some("/home/user/proj/ops".into()));
    assert_eq!(project(5), Some("/home/user/proj/ide app".into()));
    assert_eq!(project(6), Some("/home/user/proj/spec".into()));
}

#[test]
fn kiro_cli_sessions_resume_and_ide_sessions_do_not() {
    let info = registry()
        .iter()
        .find(|a| a.info().id == HarnessId::Kir)
        .unwrap()
        .info();
    let resume = |store: &str| {
        let desc = info.stores.iter().find(|s| s.id == store).unwrap();
        match desc.resume {
            aigrep_core::ResumeSpec::Command { template, .. } => Some(template),
            aigrep_core::ResumeSpec::Unavailable { .. } => None,
        }
    };
    assert_eq!(resume("v3"), Some("kiro-cli chat --resume-id {id}"));
    assert_eq!(resume("cli2"), Some("kiro-cli chat --resume-id {id}"));
    assert_eq!(resume("cli-db"), Some("kiro-cli chat --resume-id {id}"));
    assert_eq!(resume("cli1"), Some("kiro-cli chat --resume"));
    assert_eq!(resume("ide"), None);
}

#[test]
fn kiro_splits_tool_calls_into_shell_diff_and_tool() {
    let read = kiro();
    let roles = |i: usize| -> Vec<(Role, String)> {
        read.sessions[i]
            .messages
            .iter()
            .map(|m| (m.role, m.text.lines().next().unwrap_or("").to_owned()))
            .collect()
    };
    let s = |v: &[(Role, &str)]| -> Vec<(Role, String)> {
        v.iter().map(|(r, t)| (*r, t.to_string())).collect()
    };
    assert_eq!(
        roles(0),
        s(&[
            (Role::User, "Why is the login test flaky?"),
            (Role::Agent, "It races the session cookie. Await it:"),
            (Role::Code, "await page.waitForResponse('/session');"),
            (Role::Shell, "npm test -- login"),
            (Role::Diff, "/home/user/proj/auth/test/login.spec.ts"),
            (Role::Tool, "readFile /home/user/proj/auth/README.md"),
        ])
    );
    assert!(read.sessions[0].messages[3].text.contains("1 passing"));
    assert_eq!(
        roles(2),
        s(&[
            (Role::User, "Bump node to 24 in CI"),
            (Role::Agent, "Updating the workflow."),
            (Role::Diff, "/home/user/proj/web/.github/workflows/ci.yml"),
            (Role::Shell, "npm ci"),
        ])
    );
    assert!(read.sessions[2].messages[3]
        .text
        .contains("added 812 packages"));
    assert_eq!(
        roles(4),
        s(&[
            (Role::User, "Why does the cron job run twice?"),
            (Role::Agent, "Checking the crontab."),
            (Role::Shell, "crontab -l"),
            (Role::Agent, "It is scheduled in both crontab and systemd."),
        ])
    );
    assert!(read.sessions[4].messages[2]
        .text
        .contains("0 * * * * run.sh"));
    assert_eq!(
        roles(5),
        s(&[
            (Role::User, "Add dark mode to the settings page"),
            (Role::Agent, "I'll read the theme file first."),
            (Role::Tool, "readFile src/theme.ts"),
            (Role::Agent, "Dark mode added to settings."),
        ])
    );
    assert!(read.sessions[5].messages[2]
        .text
        .contains("export const light"));
}

/// The relative paths an adapter discovers under `home`, given extra env vars.
fn discovered(
    code: HarnessId,
    home: &std::path::Path,
    vars: &[(&str, std::path::PathBuf)],
) -> Vec<String> {
    let mut all = vec![(
        "AIGREP_HOME".to_string(),
        home.join("aigrep").display().to_string(),
    )];
    all.extend(
        vars.iter()
            .map(|(k, v)| (k.to_string(), v.display().to_string())),
    );
    let env = aigrep_core::Env::new(home.to_path_buf(), home.join(".local/share"), all);
    let adapter = registry().iter().find(|a| a.info().id == code).unwrap();
    discover(*adapter, &env)
        .files
        .into_iter()
        .map(|f| {
            let rel = f.path.strip_prefix(home).unwrap();
            format!("{} {}", f.store, rel.to_string_lossy().replace('\\', "/"))
        })
        .collect()
}

fn touch(path: std::path::PathBuf) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, b"").unwrap();
}

#[test]
fn kiro_finds_its_stores_on_macos_windows_and_linux_and_under_kiro_home() {
    let home = tempfile::TempDir::new().unwrap();
    let h = home.path();
    let agent = "User/globalStorage/kiro.kiroagent/0cc175b9c0f1b6a831c399e269772661/x.chat";
    touch(h.join("Library/Application Support/kiro-cli/data.sqlite3"));
    touch(h.join("Library/Application Support/Kiro").join(agent));
    touch(h.join("AppData/Local/kiro-cli/data.sqlite3"));
    touch(h.join("AppData/Roaming/amazon-q/data.sqlite3"));
    touch(h.join("AppData/Roaming/Kiro").join(agent));
    touch(h.join(".kiro-server/data").join(agent));
    touch(h.join("xdg/kiro-cli/data.sqlite3"));
    touch(h.join("cfg/Kiro").join(agent));
    touch(h.join("kh/sessions/abc/sess_1/messages.jsonl"));
    touch(h.join("kh/sessions/cli/2.jsonl"));
    let found = discovered(
        HarnessId::Kir,
        h,
        &[
            ("KIRO_HOME", h.join("kh")),
            ("XDG_DATA_HOME", h.join("xdg")),
            ("XDG_CONFIG_HOME", h.join("cfg")),
        ],
    );
    let chat = |root: &str| format!("ide {root}/{agent}");
    assert_eq!(
        found,
        [
            "v3 kh/sessions/abc/sess_1/messages.jsonl".to_string(),
            "cli2 kh/sessions/cli/2.jsonl".into(),
            "cli-db xdg/kiro-cli/data.sqlite3".into(),
            "cli-db Library/Application Support/kiro-cli/data.sqlite3".into(),
            "cli-db AppData/Local/kiro-cli/data.sqlite3".into(),
            "cli-db AppData/Roaming/amazon-q/data.sqlite3".into(),
            chat("cfg/Kiro"),
            chat("Library/Application Support/Kiro"),
            chat("AppData/Roaming/Kiro"),
            chat(".kiro-server/data"),
        ]
    );
}

#[test]
fn antigravity_finds_its_three_roots_under_the_home_on_every_os() {
    let home = tempfile::TempDir::new().unwrap();
    let h = home.path();
    touch(h.join(".gemini/antigravity-cli/conversations/c.db"));
    touch(h.join(".gemini/antigravity-cli/conversations/c.db-wal"));
    touch(h.join(".gemini/antigravity/conversations/a.pb"));
    touch(h.join(".gemini/antigravity-ide/brain/i/.system_generated/logs/transcript.jsonl"));
    touch(h.join(".gemini/antigravity-ide/conversations/i.pb"));
    assert_eq!(
        discovered(HarnessId::Agy, h, &[]),
        [
            "cli .gemini/antigravity-cli/conversations/c.db",
            "app .gemini/antigravity/conversations/a.pb",
            "ide .gemini/antigravity-ide/brain/i/.system_generated/logs/transcript.jsonl",
        ]
    );
}
