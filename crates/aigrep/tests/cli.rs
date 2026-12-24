use std::process::Command;

fn run(bin: &str, arg: &str) -> String {
    let out = Command::new(bin).arg(arg).output().expect("binary runs");
    assert!(out.status.success(), "{bin} {arg} failed");
    String::from_utf8(out.stdout).expect("utf-8 stdout")
}

#[test]
fn the_binary_prints_the_version() {
    let version = env!("CARGO_PKG_VERSION");
    assert!(run(env!("CARGO_BIN_EXE_aigrep"), "--version").contains(version));
}

#[test]
fn help_names_the_binary() {
    let usage = run(env!("CARGO_BIN_EXE_aigrep"), "--help")
        .lines()
        .find(|l| l.starts_with("Usage: "))
        .map(str::to_owned);
    let usage_bin = usage.as_deref().and_then(|l| l.split_whitespace().nth(1));
    assert_eq!(usage_bin, Some("aigrep"), "usage line was {usage:?}");
}

#[test]
fn help_describes_semantic_search_as_shipped() {
    let bin = env!("CARGO_BIN_EXE_aigrep");
    let top = run(bin, "--help");
    let out = Command::new(bin)
        .args(["index", "--help"])
        .output()
        .unwrap();
    let index = String::from_utf8(out.stdout).unwrap();
    assert!(top.contains("semantic"), "{top}");
    for flag in ["--semantic", "--semantic-model", "--yes", "--no-semantic"] {
        assert!(index.contains(flag), "{index}");
    }
    for help in [&top, &index] {
        assert!(!help.contains("v1.1") && !help.contains("coming"), "{help}");
    }
}

/// Runs `aigrep <args>` with `HOME` at `home` and the index in `aigrep_home`, with no harness
/// store variable leaking in from the machine.
fn aigrep_at(
    home: &std::path::Path,
    aigrep_home: &std::path::Path,
    args: &[&str],
) -> std::process::Output {
    program_at(env!("CARGO_BIN_EXE_aigrep"), home, aigrep_home)
        .args(args)
        .output()
        .expect("binary runs")
}

/// The pinned models with their downloads on a closed local port, for `AIGREP_SEMANTIC_MODELS`: a
/// test that starts a download by mistake fails at once, instead of fetching the real model.
/// `semantic_download.rs` tests downloads, from a local server.
fn unreachable_models() -> &'static std::path::Path {
    static PATH: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
    PATH.get_or_init(|| {
        let pinned = include_str!("../../aigrep-core/semantic-models.json");
        let path =
            std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("unreachable-models.json");
        std::fs::write(
            &path,
            pinned.replace("https://github.com/", "http://127.0.0.1:1/"),
        )
        .unwrap();
        path
    })
}

#[test]
fn a_test_here_that_starts_a_download_fails() {
    let home = tempfile::TempDir::new().unwrap();
    let aigrep_home = tempfile::TempDir::new().unwrap();
    let out = aigrep_at(
        home.path(),
        aigrep_home.path(),
        &["index", "--semantic", "--yes"],
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{stderr}");
    assert!(stderr.contains("127.0.0.1"), "{stderr}");
}

/// `program` with the environment of [`aigrep_at`].
fn program_at(program: &str, home: &std::path::Path, aigrep_home: &std::path::Path) -> Command {
    let mut command = Command::new(program);
    command
        .env("HOME", home)
        .env("AIGREP_HOME", aigrep_home)
        .env("AIGREP_SEMANTIC_MODELS", unreachable_models())
        .env("TZ", "UTC");
    for var in [
        "CLAUDE_CONFIG_DIR",
        "CODEX_HOME",
        "XDG_DATA_HOME",
        "OPENCODE_DB",
        "XDG_CONFIG_HOME",
        "APPDATA",
        "VSCODE_APPDATA",
        "VSCODE_PORTABLE",
        "VIBE_HOME",
        "CONTINUE_GLOBAL_DIR",
        "FACTORY_HOME",
        "FLATPAK_XDG_DATA_HOME",
        "LOCALAPPDATA",
        "GOOSE_PATH_ROOT",
        "DEVIN_SESSIONS_DIR",
        "DEVIN_DATA_DIR",
        "CLINE_DIR",
        "CLINE_DATA_DIR",
        "CLINE_SESSION_DATA_DIR",
        "KILO_DB",
        "COPILOT_HOME",
        "XDG_STATE_HOME",
        "GROK_HOME",
        "QWEN_HOME",
        "QWEN_RUNTIME_DIR",
        "KIRO_HOME",
    ] {
        command.env_remove(var);
    }
    command
}

/// Runs `aigrep <args>` over the Claude Code fixture home, with the index in a temp `AIGREP_HOME`.
fn aigrep_on_fixture(args: &[&str]) -> (std::process::Output, tempfile::TempDir) {
    aigrep_on_fixture_with("", args)
}

/// [`aigrep_on_fixture`] with this `config.toml` in `AIGREP_HOME`.
fn aigrep_on_fixture_with(
    config: &str,
    args: &[&str],
) -> (std::process::Output, tempfile::TempDir) {
    let home = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../aigrep-core/tests/fixtures/cla/home");
    let aigrep_home = tempfile::TempDir::new().unwrap();
    if !config.is_empty() {
        std::fs::write(aigrep_home.path().join("config.toml"), config).unwrap();
    }
    let out = aigrep_at(&home, aigrep_home.path(), args);
    (out, aigrep_home)
}

#[test]
fn headless_search_prints_grouped_plain_text() {
    let (out, aigrep_home) = aigrep_on_fixture(&["rate limit"]);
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
    let (out, _home) = aigrep_on_fixture(&["zebra crossing"]);
    assert!(out.status.success());
    assert_eq!(String::from_utf8(out.stdout).unwrap(), "0 hits\n");
}

fn stdout_of(out: &std::process::Output) -> String {
    assert!(
        out.status.success(),
        "status {:?}, stderr: {}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout.clone()).unwrap()
}

#[test]
fn json_prints_one_line_per_hit() {
    let (out, _home) = aigrep_on_fixture(&["rate limit", "--json"]);
    let stdout = stdout_of(&out);
    let lines: Vec<serde_json::Value> = stdout
        .lines()
        .map(|l| serde_json::from_str(l).expect("each line is JSON"))
        .collect();
    assert_eq!(lines.len(), 5);
    let first = lines
        .iter()
        .find(|l| l["text"].as_str().unwrap().starts_with("Why does"))
        .unwrap();
    assert_eq!(first["harness"], "cla");
    assert_eq!(first["id"], "11111111-1111-4111-8111-111111111111");
    assert_eq!(first["project"], "/tmp/demo");
    assert_eq!(first["title"], "Fix rate limit retries");
    assert_eq!(first["branch"], "main");
    assert_eq!(
        first["models"],
        serde_json::json!(["claude-opus-5-5", "claude-sonnet-5"])
    );
    assert_eq!(first["started"], "2026-11-02T14:03:00Z");
    assert_eq!(first["updated"], "2026-11-02T14:09:00Z");
    assert_eq!(first["role"], "user");
    assert_eq!(first["msg_idx"], 0);
    assert_eq!(first["ranges"], serde_json::json!([[44, 48], [49, 54]]));
    assert!(first["relevance"].as_f64().unwrap() > 0.0);
}

#[test]
fn flags_narrow_the_query_like_facets() {
    let (out, _home) = aigrep_on_fixture(&[
        "limit",
        "--harness",
        "cla,cdx",
        "--role",
        "agent",
        "--after",
        "2026-11-01",
        "--project",
        "demo",
    ]);
    let stdout = stdout_of(&out);
    assert!(
        stdout.contains("◇ The client retries without backoff"),
        "{stdout}"
    );
    assert!(stdout.ends_with("\n1 hit · 1 session\n"), "{stdout}");
}

#[test]
fn limit_caps_the_sessions() {
    let (out, _home) = aigrep_on_fixture(&["rate limit", "--limit", "1"]);
    let stdout = stdout_of(&out);
    assert!(stdout.ends_with(" · 1 session\n"), "{stdout}");
}

#[test]
fn regex_and_fuzzy_modes_are_available() {
    let (out, _home) = aigrep_on_fixture(&["--mode", "regex", r"rs:\d+: retry"]);
    assert!(stdout_of(&out).ends_with("\n1 hit · 1 session\n"));
    let (out, _home) = aigrep_on_fixture(&["--mode", "fuzzy", "retr backof"]);
    assert!(stdout_of(&out).ends_with("\n2 hits · 1 session\n"));
}

#[test]
fn any_invalid_token_exits_2_with_an_error() {
    for args in [
        &["harnes:cla rate"][..],
        &["rate role:boss"],
        &["rate", "--harness", "xyz"],
        &["rate", "--after", "soon"],
        &["--mode", "regex", "rate ("],
    ] {
        let (out, _home) = aigrep_on_fixture(args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
        let stderr = String::from_utf8(out.stderr).unwrap();
        assert!(stderr.contains("invalid"), "{args:?}: {stderr}");
    }
}

#[test]
fn file_lists_the_sessions_that_touched_it() {
    let (out, _home) = aigrep_on_fixture(&["--file", "src/client.rs"]);
    let stdout = stdout_of(&out);
    assert_eq!(
        stdout,
        "cla · Claude Code · 1 session\n\
         \x20 2026-11-02 14:09  /tmp/demo  ⎇ main  11111111\n\
         \n1 session\n"
    );
    let (out, _home) = aigrep_on_fixture(&["--file", "nothing.rs"]);
    assert_eq!(stdout_of(&out), "0 sessions\n");
    let (out, _home) = aigrep_on_fixture(&["--file", "client.rs", "--json"]);
    let line: serde_json::Value = serde_json::from_str(stdout_of(&out).trim()).unwrap();
    assert_eq!(line["id"], "11111111-1111-4111-8111-111111111111");
}

#[test]
fn mcp_is_a_search_query_not_a_subcommand() {
    // The MCP server ships as its own package, `npx @aigrep/mcp`.
    let (out, _home) = aigrep_on_fixture(&["mcp"]);
    let (json, _home) = aigrep_on_fixture(&["mcp", "--json"]);
    assert!(!stdout_of(&out).contains("v1.1"));
    assert!(json.status.success());
}

/// Runs `aigrep <args>` over the Claude Code fixture home with an existing `AIGREP_HOME`.
fn aigrep_in(aigrep_home: &std::path::Path, args: &[&str]) -> (bool, String) {
    let home = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../aigrep-core/tests/fixtures/cla/home");
    let out = aigrep_at(&home, aigrep_home, args);
    (out.status.success(), String::from_utf8(out.stdout).unwrap())
}

#[test]
fn index_runs_one_incremental_rescan_and_rebuild_starts_over() {
    let aigrep_home = tempfile::TempDir::new().unwrap();
    let first = aigrep_in(aigrep_home.path(), &["index"]);
    assert_eq!(
        first,
        (
            true,
            "indexed · 3 files read · 3 sessions written · 0 removed kept · 0 deleted\n".into()
        )
    );
    let second = aigrep_in(aigrep_home.path(), &["index"]);
    assert_eq!(
        second,
        (
            true,
            "indexed · 0 files read · 0 sessions written · 0 removed kept · 0 deleted\n".into()
        )
    );
    let rebuilt = aigrep_in(aigrep_home.path(), &["index", "--rebuild"]);
    assert_eq!(
        rebuilt,
        (
            true,
            "rebuilt · 3 files read · 3 sessions written · 0 removed kept · 0 deleted\n".into()
        )
    );
}

#[test]
fn mode_semantic_without_the_model_exits_2_with_the_enable_hint() {
    let (out, _home) = aigrep_on_fixture(&["--mode", "semantic", "rate limit"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(
        stderr.contains("semantic search is off · enable with aigrep index --semantic"),
        "{stderr}"
    );
}

#[test]
fn index_semantic_with_a_local_model_file_makes_mode_semantic_answer_by_meaning() {
    let model = tiny_model();
    let aigrep_home = tempfile::TempDir::new().unwrap();
    let (ok, stdout) = aigrep_in(
        aigrep_home.path(),
        &[
            "index",
            "--semantic",
            "--semantic-model",
            model.to_str().unwrap(),
        ],
    );
    assert!(ok, "{stdout}");
    assert!(stdout.contains("semantic model tiny-test"), "{stdout}");
    assert!(aigrep_home
        .path()
        .join("semantic/tiny-test/manifest.json")
        .is_file());

    let why = "Why does the API client keep failing with a Rate Limit error?";
    let (ok, stdout) = aigrep_in(aigrep_home.path(), &["--mode", "semantic", why, "--json"]);
    assert!(ok, "{stdout}");
    let lines: Vec<serde_json::Value> = stdout
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    // Every Hit carries its similarity (0–1); the closest is the Query's own text.
    assert!(
        lines.iter().all(|l| l["similarity"].is_number()),
        "{stdout}"
    );
    let best = lines
        .iter()
        .max_by(|a, b| {
            a["similarity"]
                .as_f64()
                .unwrap()
                .total_cmp(&b["similarity"].as_f64().unwrap())
        })
        .expect("hits");
    assert_eq!(best["text"], why);
    assert!(best["similarity"].as_f64().unwrap() > 0.98);
    // It holds the words too: its ranges cover them. A Hit by meaning alone has none.
    assert_ne!(best["ranges"], serde_json::json!([]));
    assert!(lines
        .iter()
        .any(|l| l["text"] != why && l["ranges"] == serde_json::json!([])));

    let (ok, stdout) = aigrep_in(aigrep_home.path(), &["--mode", "semantic", why]);
    assert!(ok);
    assert!(stdout.contains(&format!("▸ {why}")), "{stdout}");
}

/// The tiny test Semantic model, as a folder.
fn tiny_model() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../aigrep-core/tests/fixtures/semantic/tiny")
}

fn copy_tree(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let dest = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &dest);
        } else {
            std::fs::copy(entry.path(), dest).unwrap();
        }
    }
}

const WHY: &str = "Why does the API client keep failing with a Rate Limit error?";

#[test]
fn index_semantic_reports_semantic_coverage_on_stderr() {
    let (out, _home) = aigrep_on_fixture(&[
        "index",
        "--semantic",
        "--semantic-model",
        tiny_model().to_str().unwrap(),
    ]);
    assert!(out.status.success());
    let stdout = String::from_utf8(out.stdout).unwrap();
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert_eq!(stdout.lines().count(), 1, "{stdout}");
    assert!(stdout.starts_with("indexed · "), "{stdout}");
    let last = stderr.lines().last().unwrap_or_default();
    assert!(
        last.starts_with("embedding · 100% semantic coverage · ") && last.contains(" messages"),
        "{stderr}"
    );
}

#[test]
fn a_headless_semantic_search_embeds_new_messages_before_it_answers() {
    let home = tempfile::TempDir::new().unwrap();
    copy_tree(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../aigrep-core/tests/fixtures/cla/home"),
        home.path(),
    );
    // The session holding WHY arrives after the first `index --semantic`.
    let session = home
        .path()
        .join(".claude/projects/-tmp-demo/11111111-1111-4111-8111-111111111111.jsonl");
    let held = home.path().join("held.jsonl");
    std::fs::rename(&session, &held).unwrap();
    let aigrep_home = tempfile::TempDir::new().unwrap();
    let model = tiny_model();
    let out = aigrep_at(
        home.path(),
        aigrep_home.path(),
        &[
            "index",
            "--semantic",
            "--semantic-model",
            model.to_str().unwrap(),
        ],
    );
    assert!(out.status.success());
    std::fs::rename(&held, &session).unwrap();

    let out = aigrep_at(
        home.path(),
        aigrep_home.path(),
        &["--mode", "semantic", WHY, "--json"],
    );
    assert!(out.status.success());
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(
        stderr.contains("embedding · 100% semantic coverage · "),
        "{stderr}"
    );
    let stdout = String::from_utf8(out.stdout).unwrap();
    let best = stdout
        .lines()
        .map(|l| serde_json::from_str::<serde_json::Value>(l).expect("stdout holds only JSON"))
        .max_by(|a, b| {
            a["score"]
                .as_f64()
                .unwrap()
                .total_cmp(&b["score"].as_f64().unwrap())
        })
        .expect("hits");
    assert_eq!(best["text"], WHY);

    // Nothing left to embed: nothing on stderr.
    let out = aigrep_at(
        home.path(),
        aigrep_home.path(),
        &["--mode", "semantic", WHY, "--json"],
    );
    assert!(out.status.success());
    assert_eq!(String::from_utf8(out.stderr).unwrap(), "");
}

#[test]
fn sources_json_gives_the_semantic_model_coverage_and_bytes_or_null() {
    let lines = |stdout: String| -> Vec<serde_json::Value> {
        stdout
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    };
    let aigrep_home = tempfile::TempDir::new().unwrap();
    let (ok, stdout) = aigrep_in(aigrep_home.path(), &["sources", "--json"]);
    assert!(ok);
    assert!(lines(stdout)
        .iter()
        .all(|l| l["semantic"] == serde_json::Value::Null));

    let model = tiny_model();
    let (ok, _) = aigrep_in(
        aigrep_home.path(),
        &[
            "index",
            "--semantic",
            "--semantic-model",
            model.to_str().unwrap(),
        ],
    );
    assert!(ok);
    let (ok, stdout) = aigrep_in(aigrep_home.path(), &["sources", "--json"]);
    assert!(ok);
    let lines = lines(stdout);
    assert_eq!(lines.len(), aigrep_core::adapters::registry().len());
    for line in &lines {
        let semantic = &line["semantic"];
        assert_eq!(semantic["model"], "tiny-test", "{line}");
        assert_eq!(semantic["coverage"], 1.0, "{line}");
        assert!(semantic["bytes"].as_u64().unwrap() > 27_000, "{line}");
    }
}

fn aigrep_init(shell: &str) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_aigrep"))
        .args(["init", shell])
        .output()
        .unwrap()
}

#[test]
fn init_prints_a_wrapper_for_each_supported_shell() {
    for (shell, defines) in [
        ("zsh", "aigrep() {"),
        ("bash", "aigrep() {"),
        ("fish", "function aigrep"),
        ("pwsh", "function aigrep {"),
    ] {
        let out = aigrep_init(shell);
        assert!(out.status.success(), "aigrep init {shell} failed");
        let text = stdout_of(&out);
        assert!(text.contains(defines), "{shell}:\n{text}");
        assert!(text.contains("AIGREP_CD_FILE"), "{shell}:\n{text}");
    }
}

#[test]
fn init_refuses_an_unsupported_shell_with_the_supported_list() {
    let out = aigrep_init("nu");
    assert!(!out.status.success());
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        "aigrep: unsupported shell · supported: zsh bash fish pwsh\n"
    );
}

/// Sources `aigrep init <shell>` in a real shell, with a fake `aigrep` on `PATH` that writes `target`
/// to the cd file, and returns the shell's working directory afterwards.
fn cd_through_wrapper(shell: &str, target: &std::path::Path) -> String {
    let dir = tempfile::TempDir::new().unwrap();
    let bin = dir.path().join("bin");
    std::fs::create_dir(&bin).unwrap();
    let fake = bin.join("aigrep");
    std::fs::write(
        &fake,
        format!(
            "#!/bin/sh\n[ -n \"$AIGREP_CD_FILE\" ] && printf %s '{}' > \"$AIGREP_CD_FILE\"\nexit 3\n",
            target.display()
        ),
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let hook = stdout_of(&aigrep_init(shell));
    let script = format!("{hook}\naigrep; echo \"status=$?\"; pwd; ls \"${{TMPDIR:-/tmp}}\" | grep -c '^aigrep-cd' || true\n");
    let out = Command::new(shell)
        .arg("-c")
        .arg(script)
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .env("TMPDIR", dir.path())
        .env_remove("AIGREP_CD_FILE")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    stdout_of(&out)
}

#[cfg(unix)]
#[test]
fn the_wrapper_cds_into_the_path_aigrep_wrote_and_removes_the_file() {
    let target = tempfile::TempDir::new().unwrap();
    let target = target.path().join("my project");
    std::fs::create_dir(&target).unwrap();
    for shell in ["bash", "zsh"] {
        if Command::new(shell).arg("-c").arg("true").output().is_err() {
            continue;
        }
        let out = cd_through_wrapper(shell, &target);
        assert_eq!(
            out,
            format!("status=3\n{}\n0\n", target.display()),
            "{shell}"
        );
    }
}

#[test]
fn sources_lists_every_harness_with_its_status() {
    let (out, _home) = aigrep_on_fixture(&["sources"]);
    assert!(out.status.success());
    let stdout = String::from_utf8(out.stdout).unwrap();
    let lines: Vec<&str> = stdout.lines().collect();
    let cla = lines
        .iter()
        .position(|l| l.starts_with("cla  Claude Code"))
        .unwrap();
    assert!(lines[cla].contains("full"), "{stdout}");
    assert!(lines[cla].contains("3 sessions"), "{stdout}");
    assert!(lines[cla].contains("indexed just now"), "{stdout}");
    assert!(lines[cla].ends_with("⚠ adapter"), "{stdout}");
    assert_eq!(lines[cla + 1].trim(), "store   ~/.claude/projects");
    assert!(
        lines[cla + 2].contains("resume  claude --resume <session-id>"),
        "{stdout}"
    );
    assert!(
        lines[cla + 3]
            .trim()
            .starts_with("⚠ 1 unreadable record · first: line 21:"),
        "{stdout}"
    );
    let cdx = lines
        .iter()
        .find(|l| l.starts_with("cdx  Codex CLI"))
        .unwrap();
    assert!(cdx.ends_with("not found"), "{stdout}");
    let harnesses = aigrep_core::adapters::registry().len();
    assert!(
        stdout.ends_with(&format!("\n{harnesses} harnesses · 1 found · 3 sessions\n")),
        "{stdout}"
    );
}

#[test]
fn sources_json_prints_one_line_per_harness() {
    let (out, _home) = aigrep_on_fixture(&["sources", "--json"]);
    assert!(out.status.success());
    let stdout = String::from_utf8(out.stdout).unwrap();
    let lines: Vec<serde_json::Value> = stdout
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), aigrep_core::adapters::registry().len());
    let cla = &lines[0];
    assert_eq!(cla["harness"], "cla");
    assert_eq!(cla["name"], "Claude Code");
    assert_eq!(cla["support"], "full");
    assert_eq!(cla["family"], "anthropic");
    assert_eq!(cla["found"], true);
    assert_eq!(cla["sessions"], 3);
    assert!(cla["bytes"].as_u64().unwrap() > 0);
    assert!(cla["indexed"].is_string());
    assert_eq!(cla["status"], "warning");
    assert_eq!(cla["stores"][0]["label"], "~/.claude/projects");
    assert_eq!(
        cla["resume"],
        "claude --resume <session-id> · from the project folder only"
    );
    assert_eq!(cla["warnings"][0]["kind"], "parse_errors");
    assert_eq!(cla["warnings"][0]["count"], 1);
    assert!(cla["warnings"][0]["text"]
        .as_str()
        .unwrap()
        .starts_with("1 unreadable record"));
    let cdx = lines.iter().find(|l| l["harness"] == "cdx").unwrap();
    assert_eq!(cdx["status"], "not found");
    assert_eq!(cdx["found"], false);
    assert!(cdx["indexed"].is_null());
}

#[test]
fn sources_count_removed_sessions_also_of_a_harness_whose_stores_are_gone() {
    let m = RemovedSession::new();
    let cla = |args: &[&str]| {
        let out = stdout_of(&m.run(args));
        let first = out.lines().next().unwrap().to_string();
        (first, out)
    };
    let (line, out) = cla(&["sources"]);
    assert!(line.contains("3 sessions, 1 removed  ·  "), "{line}");
    assert!(out.ends_with(" found · 3 sessions, 1 removed\n"), "{out}");
    let (json, _) = cla(&["sources", "--json"]);
    assert_eq!(json_lines(&json)[0]["removed"], 1);

    std::fs::remove_dir_all(m.home.path().join(".claude")).unwrap();
    let (line, out) = cla(&["sources"]);
    assert!(
        line.ends_with("not found  ·  3 removed sessions kept"),
        "{line}"
    );
    assert!(out.ends_with(" 0 found · 3 sessions, 3 removed\n"), "{out}");
}

#[test]
fn headless_search_follows_the_saved_case() {
    let aigrep_home = tempfile::TempDir::new().unwrap();
    // Smart (the default): no capital, so case is ignored.
    let (ok, out) = aigrep_in(aigrep_home.path(), &["rate limit"]);
    assert!(ok);
    assert!(out.ends_with("\n5 hits · 3 sessions\n"), "{out}");
    std::fs::write(
        aigrep_home.path().join("config.toml"),
        "[search]\ncase = \"exact\"\n",
    )
    .unwrap();
    let (ok, out) = aigrep_in(aigrep_home.path(), &["rate limit"]);
    assert!(ok);
    assert!(!out.contains("Rate Limit"), "{out}");
    assert!(out.ends_with("\n4 hits · 3 sessions\n"), "{out}");
}

/// Runs `aigrep` (the TUI) in a pseudo-terminal from util-linux `script`, with stdout captured
/// as in `cd "$(aigrep)"`, and returns what aigrep wrote to stdout. `keys` are typed in turn, each
/// once the screen shows its `wait_for` text.
#[cfg(target_os = "linux")]
fn aigrep_tui_captured(
    home: &std::path::Path,
    aigrep_home: &std::path::Path,
    keys: &[(&str, &str)],
) -> Option<String> {
    let mut index = Command::new(env!("CARGO_BIN_EXE_aigrep"));
    isolated(&mut index, home, aigrep_home);
    assert!(index.arg("index").output().unwrap().status.success());

    let out = aigrep_home.join("stdout");
    aigrep_tui(home, aigrep_home, &format!("> '{}'", out.display()), keys)?;
    Some(std::fs::read_to_string(out).unwrap())
}

/// Only these variables: no real harness store leaks in.
#[cfg(target_os = "linux")]
fn isolated(cmd: &mut Command, home: &std::path::Path, aigrep_home: &std::path::Path) {
    cmd.env_clear()
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("HOME", home)
        .env("AIGREP_HOME", aigrep_home)
        .env("AIGREP_SEMANTIC_MODELS", unreachable_models())
        .env("TZ", "UTC")
        .env("SHELL", "/bin/sh")
        .env("TERM", "xterm-256color");
}

/// Runs `aigrep <redirect>` in a pseudo-terminal until it exits, typing `keys` as
/// [`aigrep_tui_captured`] does. Returns what the terminal showed after the last key.
#[cfg(target_os = "linux")]
fn aigrep_tui(
    home: &std::path::Path,
    aigrep_home: &std::path::Path,
    redirect: &str,
    keys: &[(&str, &str)],
) -> Option<String> {
    use std::io::{Read, Write};
    use std::process::Stdio;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    if Command::new("script").arg("--version").output().is_err() {
        eprintln!("skipped: no util-linux `script`");
        return None;
    }
    let mut cmd = Command::new("script");
    isolated(&mut cmd, home, aigrep_home);
    let mut child = cmd
        .arg("-qec")
        .arg(format!(
            "stty rows 40 cols 132; '{}' {redirect}",
            env!("CARGO_BIN_EXE_aigrep")
        ))
        .arg("/dev/null")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let screen = Arc::new(Mutex::new(Vec::new()));
    let mut tty = child.stdout.take().unwrap();
    let sink = Arc::clone(&screen);
    let reader = std::thread::spawn(move || {
        let mut buf = [0u8; 4096];
        while let Ok(n @ 1..) = tty.read(&mut buf) {
            sink.lock().unwrap().extend_from_slice(&buf[..n]);
        }
    });
    let csi = regex::Regex::new(r"\x1b\[[0-9;?<>]*[a-zA-Z]").unwrap();
    let mut stdin = child.stdin.take().unwrap();
    for (wait_for, key) in keys {
        let start = Instant::now();
        loop {
            let text = csi
                .replace_all(&String::from_utf8_lossy(&screen.lock().unwrap()), "")
                .into_owned();
            if text.contains(wait_for) {
                break;
            }
            assert!(
                start.elapsed() < Duration::from_secs(20),
                "never showed {wait_for:?}:\n{text}"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
        screen.lock().unwrap().clear();
        stdin.write_all(key.as_bytes()).unwrap();
        stdin.flush().unwrap();
    }
    let start = Instant::now();
    while child.try_wait().unwrap().is_none() {
        if start.elapsed() > Duration::from_secs(20) {
            child.kill().unwrap();
            panic!("aigrep didn't exit");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    reader.join().unwrap();
    let screen = screen.lock().unwrap();
    Some(
        csi.replace_all(&String::from_utf8_lossy(&screen), "")
            .into_owned(),
    )
}

#[cfg(target_os = "linux")]
#[test]
fn print_path_prints_only_the_project_on_stdout() {
    let tmp = tempfile::TempDir::new().unwrap();
    let (home, aigrep_home, project) = (
        tmp.path().join("home"),
        tmp.path().join("aigrep"),
        tmp.path().join("project"),
    );
    // The demo session, its project moved to a folder that exists.
    let session = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(
        "../aigrep-core/tests/fixtures/cla/home/.claude/projects/-tmp-demo/\
         11111111-1111-4111-8111-111111111111.jsonl",
    );
    let store = home.join(".claude/projects/-project");
    for dir in [&store, &aigrep_home, &project] {
        std::fs::create_dir_all(dir).unwrap();
    }
    let text = std::fs::read_to_string(session).unwrap();
    std::fs::write(
        store.join("11111111-1111-4111-8111-111111111111.jsonl"),
        text.replace("/tmp/demo", &project.display().to_string()),
    )
    .unwrap();
    std::fs::write(
        aigrep_home.join("config.toml"),
        "[actions]\non_enter = \"print\"\n",
    )
    .unwrap();

    let keys = [("search everything", "rate limit\r"), ("3 hits", "\r")];
    let Some(stdout) = aigrep_tui_captured(&home, &aigrep_home, &keys) else {
        return;
    };
    assert_eq!(stdout, format!("{}\n", project.display()));
}

#[test]
fn a_saved_default_range_narrows_headless_results_unless_the_query_has_its_own() {
    let aigrep_home = tempfile::TempDir::new().unwrap();
    // The fixture sessions are from October and November 2026: older than 7 days.
    std::fs::write(
        aigrep_home.path().join("config.toml"),
        "[search]\nafter = \"7d\"\n",
    )
    .unwrap();
    let (ok, out) = aigrep_in(aigrep_home.path(), &["rate limit"]);
    assert!(ok);
    assert_eq!(out, "0 hits\n");
    let (ok, out) = aigrep_in(aigrep_home.path(), &["rate limit after:2026-10-01"]);
    assert!(ok);
    assert!(out.ends_with("\n5 hits · 3 sessions\n"), "{out}");
}

#[test]
fn headless_search_leaves_subagent_sessions_out_when_the_config_says_so() {
    let (out, _home) = aigrep_on_fixture(&["--json", "rate limit"]);
    assert!(stdout_of(&out).contains("agent-a1b2c3"));
    let (out, _home) =
        aigrep_on_fixture_with("[index]\nsubagents = false\n", &["--json", "rate limit"]);
    let json = stdout_of(&out);
    assert!(!json.contains("agent-a1b2c3"), "{json}");
    assert!(
        json.contains("11111111-1111-4111-8111-111111111111"),
        "{json}"
    );
}

/// The platform dirs below are Linux's (`dirs` with no `XDG_*` set).
#[cfg(target_os = "linux")]
#[test]
fn the_index_opens_in_the_dir_index_location_names() {
    let home = tempfile::TempDir::new().unwrap();
    let aigrep_index = || {
        let out = Command::new(env!("CARGO_BIN_EXE_aigrep"))
            .arg("index")
            .env_clear()
            .env("HOME", home.path())
            .output()
            .expect("binary runs");
        assert!(out.status.success(), "{out:?}");
    };
    let data = home.path().join(".local/share/aigrep/index.db");
    let cache = home.path().join(".cache/aigrep/index.db");
    aigrep_index();
    assert!(data.is_file() && !cache.exists());

    std::fs::create_dir_all(home.path().join(".aigrep")).unwrap();
    std::fs::write(
        home.path().join(".aigrep/config.toml"),
        "[index]\nlocation = \"cache\"\n",
    )
    .unwrap();
    aigrep_index();
    assert!(cache.is_file());
}

/// A Claude Code home whose session `22222222…` is a removed one: indexed, then its store file
/// deleted.
struct RemovedSession {
    home: tempfile::TempDir,
    aigrep_home: tempfile::TempDir,
}

impl RemovedSession {
    fn new() -> Self {
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../aigrep-core/tests/fixtures/cla/home");
        let machine = RemovedSession {
            home: tempfile::TempDir::new().unwrap(),
            aigrep_home: tempfile::TempDir::new().unwrap(),
        };
        copy_tree(&fixture, machine.home.path());
        assert!(machine.run(&["index"]).status.success());
        std::fs::remove_file(
            machine
                .home
                .path()
                .join(".claude/projects/-tmp-gone/22222222-2222-4222-8222-222222222222.jsonl"),
        )
        .unwrap();
        machine
    }

    fn run(&self, args: &[&str]) -> std::process::Output {
        aigrep_at(self.home.path(), self.aigrep_home.path(), args)
    }

    /// The ids of the removed sessions a headless search finds.
    fn removed(&self) -> Vec<String> {
        let out = self.run(&["limit removed:yes", "--json"]);
        json_lines(&stdout_of(&out))
            .iter()
            .map(|line| line["id"].as_str().unwrap().to_string())
            .collect()
    }

    /// Runs `aigrep <args>` on a terminal (util-linux `script`), typing `answer`; `None`
    /// without `script`.
    #[cfg(target_os = "linux")]
    fn on_a_terminal(&self, args: &str, answer: &str) -> Option<(i32, String)> {
        use std::io::Write;
        use std::process::Stdio;
        if Command::new("script").arg("--version").output().is_err() {
            eprintln!("skipped: no util-linux `script`");
            return None;
        }
        let line = format!("'{}' {args}", env!("CARGO_BIN_EXE_aigrep"));
        let mut child = program_at("script", self.home.path(), self.aigrep_home.path())
            .args(["-qec", &line, "/dev/null"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(answer.as_bytes()).unwrap();
        drop(stdin);
        let out = child.wait_with_output().unwrap();
        Some((
            out.status.code().unwrap_or(-1),
            String::from_utf8(out.stdout).unwrap(),
        ))
    }
}

fn json_lines(text: &str) -> Vec<serde_json::Value> {
    text.lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

const GONE: &str = "22222222-2222-4222-8222-222222222222";

#[test]
fn index_says_how_many_removed_sessions_it_kept_or_deleted() {
    let kept = RemovedSession::new();
    assert_eq!(
        stdout_of(&kept.run(&["index"])),
        "indexed · 0 files read · 0 sessions written · 1 removed kept · 0 deleted\n"
    );
    std::fs::write(
        kept.aigrep_home.path().join("config.toml"),
        "[index]\nremoved = \"delete\"\n",
    )
    .unwrap();
    assert_eq!(
        stdout_of(&kept.run(&["index"])),
        "indexed · 0 files read · 0 sessions written · 0 removed kept · 1 deleted\n"
    );
}

#[test]
fn headless_output_says_which_sessions_are_removed() {
    let m = RemovedSession::new();
    let lines = json_lines(&stdout_of(&m.run(&["limit", "--json"])));
    assert!(lines.len() > 1);
    for line in &lines {
        assert_eq!(line["removed"], line["id"] == GONE, "{line}");
    }
    let plain = stdout_of(&m.run(&["limit"]));
    let marked: Vec<&str> = plain.lines().filter(|l| l.contains("removed")).collect();
    assert_eq!(
        marked,
        ["  2026-10-20 09:02  /tmp/gone  ⎇ feature/login  22222222  1 hit  removed"]
    );
}

#[test]
fn index_prune_without_a_terminal_refuses_unless_yes() {
    let m = RemovedSession::new();
    let out = m.run(&["index", "--prune"]);
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.contains("add --yes"), "{stderr}");
    assert_eq!(m.removed(), [GONE]);

    let out = m.run(&["index", "--prune", "--yes"]);
    assert_eq!(
        stdout_of(&out).lines().last(),
        Some("pruned · 1 removed session dropped from the index")
    );
    assert!(m.removed().is_empty());
    let out = m.run(&["index", "--prune", "--yes"]);
    assert_eq!(
        stdout_of(&out).lines().last(),
        Some("pruned · 0 removed sessions dropped from the index")
    );
}

#[cfg(target_os = "linux")]
#[test]
fn index_prune_on_a_terminal_asks_and_drops_only_on_yes() {
    let m = RemovedSession::new();
    let Some((code, screen)) = m.on_a_terminal("index --prune", "n\n") else {
        return;
    };
    assert_eq!(code, 1, "{screen}");
    assert!(
        screen.contains("Drop 1 removed session from the index?"),
        "{screen}"
    );
    assert!(screen.contains("nothing dropped"), "{screen}");
    assert_eq!(m.removed(), [GONE]);

    let (code, screen) = m.on_a_terminal("index --prune", "y\n").unwrap();
    assert_eq!(code, 0, "{screen}");
    assert!(m.removed().is_empty());

    // Nothing to drop, nothing to ask.
    let (code, screen) = m.on_a_terminal("index --prune", "").unwrap();
    assert_eq!(code, 0, "{screen}");
    assert!(!screen.contains("[y/N]"), "{screen}");
}

#[test]
fn yes_and_prune_only_go_with_what_they_confirm() {
    // `--yes` alone has nothing to confirm: that starts the TUI.
    let (out, _home) = aigrep_on_fixture(&["--yes"]);
    assert_eq!(out.status.code(), Some(2));
    for other in ["--rebuild", "--semantic", "--no-semantic"] {
        let (out, _home) = aigrep_on_fixture(&["index", "--prune", other]);
        assert_eq!(out.status.code(), Some(2), "{other}");
    }
    let (out, _home) = aigrep_on_fixture(&["index", "--rebuild", "--prune", "--semantic", "--yes"]);
    assert_eq!(out.status.code(), Some(2));
}

impl RemovedSession {
    /// One removed session, marked, in an index of another format.
    fn of_another_format() -> Self {
        let m = Self::new();
        assert!(m.run(&["index"]).status.success());
        m.change_format();
        m
    }

    fn change_format(&self) {
        let conn = rusqlite::Connection::open(self.aigrep_home.path().join("index.db")).unwrap();
        let version: i32 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        conn.pragma_update(None, "user_version", version + 1)
            .unwrap();
    }

    /// Every file of `AIGREP_HOME`, with its bytes.
    fn index_files(&self) -> Vec<(std::path::PathBuf, Vec<u8>)> {
        let mut files: Vec<_> = std::fs::read_dir(self.aigrep_home.path())
            .unwrap()
            .map(|e| e.unwrap().path())
            .map(|p| (p.clone(), std::fs::read(&p).unwrap_or_default()))
            .collect();
        files.sort();
        files
    }
}

#[test]
fn without_a_terminal_no_command_drops_removed_sessions_for_a_new_format() {
    let m = RemovedSession::of_another_format();
    let before = m.index_files();
    let commands: [&[&str]; 9] = [
        // The TUI, which asks at launch.
        &[],
        &["limit"],
        &["limit", "--json"],
        &["--file", "a.rs"],
        &["sources"],
        &["index"],
        &["index", "--rebuild"],
        &["index", "--semantic"],
        &["index", "--no-semantic"],
    ];
    for args in commands {
        let out = m.run(args);
        assert!(!out.status.success(), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
        let stderr = String::from_utf8(out.stderr).unwrap();
        for part in ["1 removed session ", "`aigrep index --rebuild`"] {
            assert!(stderr.contains(part), "{args:?}: {stderr}");
        }
        assert_eq!(stderr.contains("--yes"), !args.is_empty(), "{stderr}");
        assert!(m.index_files() == before, "{args:?} changed the index");
    }
}

#[test]
fn yes_rebuilds_an_index_of_another_format() {
    let commands: [&[&str]; 5] = [
        &["limit", "--yes"],
        &["--file", "a.rs", "--yes"],
        &["sources", "--yes"],
        &["index", "--yes"],
        &["index", "--rebuild", "--yes"],
    ];
    for args in commands {
        let m = RemovedSession::of_another_format();
        let out = m.run(args);
        assert!(out.status.success(), "{args:?}: {out:?}");
        let stderr = String::from_utf8(out.stderr).unwrap();
        assert!(stderr.contains("dropping 1 removed session"), "{stderr}");
        assert!(m.removed().is_empty(), "{args:?}");
    }
}

#[test]
fn a_new_format_without_removed_sessions_rebuilds_silently() {
    let m = RemovedSession::new();
    assert!(m.run(&["index", "--prune", "--yes"]).status.success());
    m.change_format();
    let out = m.run(&["index"]);
    assert_eq!(
        stdout_of(&out),
        "indexed · 2 files read · 2 sessions written · 0 removed kept · 0 deleted\n"
    );
    assert!(out.stderr.is_empty(), "{out:?}");
}

#[test]
fn index_rebuild_without_a_terminal_refuses_to_drop_removed_sessions_unless_yes() {
    // Removed since the last rescan: not marked yet.
    let m = RemovedSession::new();
    assert_eq!(m.run(&["index", "--rebuild"]).status.code(), Some(2));
    assert_eq!(m.removed(), [GONE]);

    let before = m.index_files();
    assert_eq!(m.run(&["index", "--rebuild"]).status.code(), Some(2));
    assert!(m.index_files() == before);

    let out = m.run(&["index", "--rebuild", "--yes"]);
    assert_eq!(
        stdout_of(&out),
        "rebuilt · 2 files read · 2 sessions written · 0 removed kept · 0 deleted\n"
    );
    assert!(m.removed().is_empty());
}

#[cfg(target_os = "linux")]
#[test]
fn a_rebuild_on_a_terminal_offers_export_rebuild_or_quit() {
    for args in ["index --rebuild", "limit"] {
        let m = RemovedSession::of_another_format();
        let before = m.index_files();
        // Quit, no answer, and no folder all leave the index alone.
        for answer in ["q\n", "", "e\n"] {
            let Some((code, screen)) = m.on_a_terminal(args, answer) else {
                return;
            };
            assert_eq!(code, 1, "{screen}");
            assert!(
                screen.contains("1 removed session for good (its harness no longer keeps it)"),
                "{screen}"
            );
            assert!(screen.contains("[e]xport it as Markdown"), "{screen}");
            assert!(screen.contains("nothing rebuilt"), "{screen}");
            assert!(m.index_files() == before, "{args} {answer:?}");
        }

        let (code, screen) = m.on_a_terminal(args, "e\n~/kept\n").unwrap();
        assert_eq!(code, 0, "{screen}");
        assert_eq!(screen.matches("[q]uit").count(), 1, "asked once: {screen}");
        let kept: Vec<_> = std::fs::read_dir(m.home.path().join("kept"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        assert_eq!(kept.len(), 1);
        assert!(std::fs::read_to_string(&kept[0]).unwrap().contains(GONE));
        assert!(m.removed().is_empty());
    }

    let m = RemovedSession::of_another_format();
    let (code, screen) = m.on_a_terminal("index --rebuild", "r\n").unwrap();
    assert_eq!(code, 0, "{screen}");
    assert!(m.removed().is_empty());
}

#[cfg(target_os = "linux")]
#[test]
fn a_failed_export_rebuilds_nothing() {
    let m = RemovedSession::of_another_format();
    let before = m.index_files();
    std::fs::write(m.home.path().join("file"), "").unwrap();
    let Some((code, screen)) = m.on_a_terminal("index --rebuild", "e\n~/file\n") else {
        return;
    };
    assert_eq!(code, 1, "{screen}");
    assert!(screen.contains("the export failed"), "{screen}");
    assert!(m.index_files() == before);
}

#[cfg(target_os = "linux")]
#[test]
fn the_tui_asks_at_launch_before_a_rebuild_drops_removed_sessions() {
    let m = RemovedSession::of_another_format();
    let before = m.index_files();
    let tui = |keys: &[(&str, &str)]| aigrep_tui(m.home.path(), m.aigrep_home.path(), "", keys);
    let modal = "rebuilding drops 1 removed session";

    let Some(left) = tui(&[(modal, "q")]) else {
        return;
    };
    assert!(
        left.contains("aigrep · nothing rebuilt, the index is as it was"),
        "{left}"
    );
    assert!(m.index_files() == before);

    tui(&[
        (modal, "\r"),
        ("to a folder", "\r"),
        ("exported to ~/Downloads/aigrep-removed", "\x03"),
    ])
    .unwrap();
    let kept: Vec<_> = std::fs::read_dir(m.home.path().join("Downloads/aigrep-removed"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(kept.len(), 1);
    assert!(std::fs::read_to_string(&kept[0]).unwrap().contains(GONE));
    assert!(m.removed().is_empty());
}

#[test]
fn yes_with_semantic_confirms_only_the_download() {
    let model = tiny_model();
    let model = model.to_str().unwrap();
    let m = RemovedSession::of_another_format();
    let before = m.index_files();
    let refused: [&[&str]; 3] = [
        &["index", "--semantic", "--semantic-model", model, "--yes"],
        &["index", "--semantic", "--yes"],
        &["index", "--semantic", "--semantic-model", model],
    ];
    for args in refused {
        let out = m.run(args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
        let stderr = String::from_utf8(out.stderr).unwrap();
        for part in ["1 removed session ", "add --rebuild --yes"] {
            assert!(stderr.contains(part), "{args:?}: {stderr}");
        }
        assert!(m.index_files() == before, "{args:?} changed the index");
    }

    // `--rebuild` says what `--yes` agrees to.
    let out = m.run(&[
        "index",
        "--semantic",
        "--semantic-model",
        model,
        "--rebuild",
        "--yes",
    ]);
    assert!(out.status.success(), "{out:?}");
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.contains("dropping 1 removed session"), "{stderr}");
    assert!(m.removed().is_empty());
}

#[test]
fn semantic_yes_needs_no_more_when_a_rebuild_drops_nothing() {
    let model = tiny_model();
    let m = RemovedSession::new();
    assert!(m.run(&["index", "--prune", "--yes"]).status.success());
    m.change_format();
    let out = m.run(&[
        "index",
        "--semantic",
        "--semantic-model",
        model.to_str().unwrap(),
        "--yes",
    ]);
    assert!(out.status.success(), "{out:?}");
}

#[test]
fn a_session_vanished_since_the_last_rescan_counts_for_a_new_format() {
    let m = RemovedSession::new();
    m.change_format();
    let before = m.index_files();
    let out = m.run(&["index"]);
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.contains("1 removed session "), "{stderr}");
    assert!(m.index_files() == before);
}

#[cfg(target_os = "linux")]
#[test]
fn semantic_yes_on_a_terminal_still_asks_before_dropping_removed_sessions() {
    let model = tiny_model();
    let args = format!(
        "index --semantic --semantic-model '{}' --yes",
        model.display()
    );
    let m = RemovedSession::of_another_format();
    let before = m.index_files();
    let Some((code, screen)) = m.on_a_terminal(&args, "q\n") else {
        return;
    };
    assert_eq!(code, 1, "{screen}");
    assert!(screen.contains("nothing rebuilt"), "{screen}");
    assert!(m.index_files() == before);

    // An empty folder answer takes the suggested one, the launch modal's.
    let (code, screen) = m.on_a_terminal(&args, "e\n\n").unwrap();
    assert_eq!(code, 0, "{screen}");
    assert!(screen.contains("[~/Downloads/aigrep-removed]"), "{screen}");
    let kept = std::fs::read_dir(m.home.path().join("Downloads/aigrep-removed")).unwrap();
    assert_eq!(kept.count(), 1);
    assert!(m.removed().is_empty());
}
