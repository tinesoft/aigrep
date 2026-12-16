//! Headless output never prints a planted secret.

use std::process::Command;

#[test]
fn headless_search_prints_redacted_secrets() {
    let home = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../aigrep-core/tests/fixtures/secrets/home");
    let aigrep_home = tempfile::TempDir::new().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_aigrep"))
        .arg("planted token")
        .env("HOME", &home)
        .env("AIGREP_HOME", aigrep_home.path())
        .env("TZ", "UTC")
        .env_remove("CLAUDE_CONFIG_DIR")
        .env_remove("CODEX_HOME")
        .env_remove("XDG_DATA_HOME")
        .env_remove("OPENCODE_DB")
        .env_remove("XDG_CONFIG_HOME")
        .env_remove("APPDATA")
        .env_remove("VSCODE_APPDATA")
        .env_remove("VSCODE_PORTABLE")
        .env_remove("VIBE_HOME")
        .env_remove("CONTINUE_GLOBAL_DIR")
        .env_remove("FACTORY_HOME")
        .env_remove("FLATPAK_XDG_DATA_HOME")
        .env_remove("LOCALAPPDATA")
        .env_remove("APPDATA")
        .env_remove("GOOSE_PATH_ROOT")
        .env_remove("DEVIN_SESSIONS_DIR")
        .env_remove("DEVIN_DATA_DIR")
        .env_remove("XDG_CONFIG_HOME")
        .env_remove("VSCODE_APPDATA")
        .env_remove("VSCODE_PORTABLE")
        .env_remove("CLINE_DIR")
        .env_remove("CLINE_DATA_DIR")
        .env_remove("CLINE_SESSION_DATA_DIR")
        .env_remove("KILO_DB")
        .env_remove("COPILOT_HOME")
        .env_remove("XDG_STATE_HOME")
        .env_remove("GROK_HOME")
        .env_remove("QWEN_HOME")
        .env_remove("QWEN_RUNTIME_DIR")
        .env_remove("KIRO_HOME")
        .env_remove("LOCALAPPDATA")
        .output()
        .expect("binary runs");
    assert!(out.status.success());
    let stdout = String::from_utf8(out.stdout).unwrap();
    let stderr = String::from_utf8(out.stderr).unwrap();

    assert!(
        stdout.contains("▸ The planted token ghp_…████████ stopped working, and DB_PASSWORD=xxx…████████ is in .env"),
        "{stdout}"
    );
    for secret in [
        "ghp_eJGSSuZoaI0pNbmzNeN6vtVu8JfWJ7pq3wET",
        "ghp_bY6eNZV0oEhTzxePtzPeV0RFSWNAO9kndyTZ",
        "Q4yWzSDWQwzSuL8tJNonKSf6e5vX",
    ] {
        assert!(
            !stdout.contains(secret) && !stderr.contains(secret),
            "{secret} leaked"
        );
    }
}
