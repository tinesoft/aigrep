use std::process::Command;

fn run(bin: &str, arg: &str) -> String {
    let out = Command::new(bin).arg(arg).output().expect("binary runs");
    assert!(out.status.success(), "{bin} {arg} failed");
    String::from_utf8(out.stdout).expect("utf-8 stdout")
}

#[test]
fn both_binaries_print_the_version() {
    let version = env!("CARGO_PKG_VERSION");
    for bin in [env!("CARGO_BIN_EXE_aigrep"), env!("CARGO_BIN_EXE_aig")] {
        assert!(run(bin, "--version").contains(version));
    }
}

#[test]
fn help_names_the_invoked_binary() {
    for (bin, name) in [
        (env!("CARGO_BIN_EXE_aigrep"), "aigrep"),
        (env!("CARGO_BIN_EXE_aig"), "aig"),
    ] {
        let usage = run(bin, "--help")
            .lines()
            .find(|l| l.starts_with("Usage: "))
            .map(str::to_owned);
        let usage_bin = usage.as_deref().and_then(|l| l.split_whitespace().nth(1));
        assert_eq!(usage_bin, Some(name), "usage line was {usage:?}");
    }
}

/// Runs `aig <args>` over the Claude Code fixture home, with the index in a temp `AIGREP_HOME`.
fn aig_on_fixture(args: &[&str]) -> (std::process::Output, tempfile::TempDir) {
    let home = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../aigrep-core/tests/fixtures/cla/home");
    let aigrep_home = tempfile::TempDir::new().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_aig"))
        .args(args)
        .env("HOME", &home)
        .env("AIGREP_HOME", aigrep_home.path())
        .env("TZ", "UTC")
        .env_remove("CLAUDE_CONFIG_DIR")
        .env_remove("CODEX_HOME")
        .env_remove("XDG_DATA_HOME")
        .env_remove("OPENCODE_DB")
        .output()
        .expect("binary runs");
    (out, aigrep_home)
}

#[test]
fn headless_search_prints_grouped_plain_text() {
    let (out, aigrep_home) = aig_on_fixture(&["rate limit"]);
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let blocks = [
        "cla · Claude Code · 5 hits · 3 sessions\n",
        "  2026-11-02 14:09  /tmp/demo  ⎇ main  11111111  3 hits\n\
         \x20   ▸ Why does the API client keep failing with a Rate Limit error?\n\
         \x20   ◇ The client retries without backoff, so the rate limit trips.\n\
         \x20   ▸ /compact keep rate limit notes\n",
        "  2026-11-02 14:05  /tmp/demo  ⎇ worktree-agent-a1b2c3  agent-a1  1 hit  ↳ subagent of 11111111\n\
         \x20   ▸ Find every place that handles the rate limit header\n",
        "  2026-10-20 09:02  /tmp/gone  ⎇ feature/login  22222222  1 hit\n\
         \x20   ◇ Added the form. There is no limit on the rate of attempts yet.\n",
    ];
    for block in blocks {
        assert!(stdout.contains(block), "missing:\n{block}\nin:\n{stdout}");
    }
    assert!(stdout.starts_with(blocks[0]), "{stdout}");
    assert!(stdout.ends_with("\n5 hits · 3 sessions\n"), "{stdout}");
    assert!(aigrep_home.path().join("index.db").exists());
}

#[test]
fn headless_search_with_no_hits_says_so() {
    let (out, _home) = aig_on_fixture(&["zebra crossing"]);
    assert!(out.status.success());
    assert_eq!(String::from_utf8(out.stdout).unwrap(), "0 hits\n");
}

/// Runs `aig <args>` over the Claude Code fixture home with an existing `AIGREP_HOME`.
fn aig_in(aigrep_home: &std::path::Path, args: &[&str]) -> (bool, String) {
    let home = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../aigrep-core/tests/fixtures/cla/home");
    let out = Command::new(env!("CARGO_BIN_EXE_aig"))
        .args(args)
        .env("HOME", &home)
        .env("AIGREP_HOME", aigrep_home)
        .env("TZ", "UTC")
        .env_remove("CLAUDE_CONFIG_DIR")
        .env_remove("CODEX_HOME")
        .env_remove("XDG_DATA_HOME")
        .env_remove("OPENCODE_DB")
        .output()
        .expect("binary runs");
    (out.status.success(), String::from_utf8(out.stdout).unwrap())
}

#[test]
fn index_runs_one_incremental_rescan_and_rebuild_starts_over() {
    let aigrep_home = tempfile::TempDir::new().unwrap();
    let first = aig_in(aigrep_home.path(), &["index"]);
    assert_eq!(
        first,
        (
            true,
            "indexed · 3 files read · 3 sessions written · 0 removed\n".into()
        )
    );
    let second = aig_in(aigrep_home.path(), &["index"]);
    assert_eq!(
        second,
        (
            true,
            "indexed · 0 files read · 0 sessions written · 0 removed\n".into()
        )
    );
    let rebuilt = aig_in(aigrep_home.path(), &["index", "--rebuild"]);
    assert_eq!(
        rebuilt,
        (
            true,
            "rebuilt · 3 files read · 3 sessions written · 0 removed\n".into()
        )
    );
}

#[test]
fn index_semantic_prints_the_v1_1_notice() {
    let aigrep_home = tempfile::TempDir::new().unwrap();
    let (ok, stdout) = aig_in(aigrep_home.path(), &["index", "--semantic"]);
    assert!(ok);
    assert_eq!(stdout, "semantic search is coming in v1.1\n");
    assert!(!aigrep_home.path().join("index.db").exists());
}
