//! The `aigrep-mcp` binary: two flags, then MCP over stdio with nothing but frames on stdout.

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

use tempfile::TempDir;

fn aigrep_mcp() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_aigrep-mcp"));
    cmd.env_remove("CLAUDE_CODE_SESSION_ID");
    cmd
}

#[test]
fn version_prints_the_crate_version() {
    let out = aigrep_mcp().arg("--version").output().unwrap();
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        format!("aigrep-mcp {}\n", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn help_says_what_the_server_is_and_names_both_flags() {
    let out = aigrep_mcp().arg("--help").output().unwrap();
    assert!(out.status.success());
    let help = String::from_utf8(out.stdout).unwrap();
    assert!(help.contains("MCP"), "{help}");
    assert!(help.contains("--version"), "{help}");
    assert!(help.contains("--help"), "{help}");
}

#[test]
fn any_other_argument_is_refused_on_stderr() {
    let out = aigrep_mcp().arg("--port").output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8(out.stderr).unwrap().contains("--port"));
}

#[test]
fn stdout_carries_only_protocol_frames() {
    let home = TempDir::new().unwrap();
    let aigrep_home = TempDir::new().unwrap();
    let mut child = aigrep_mcp()
        .env("HOME", home.path())
        .env("AIGREP_HOME", aigrep_home.path())
        .env("TZ", "UTC")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let frames = [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"1"}}}"#,
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"list_sources","arguments":{}}}"#,
    ];
    for f in frames {
        writeln!(stdin, "{f}").unwrap();
    }
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut ids = vec![];
    for _ in 0..2 {
        let mut line = String::new();
        stdout.read_line(&mut line).unwrap();
        let frame: serde_json::Value = serde_json::from_str(&line)
            .unwrap_or_else(|e| panic!("not a JSON-RPC frame ({e}): {line}"));
        assert_eq!(frame["jsonrpc"], "2.0", "{line}");
        ids.push(frame["id"].clone());
        if frame["id"] == 1 {
            assert_eq!(
                frame["result"]["serverInfo"]["name"], "aigrep-mcp",
                "{line}"
            );
        } else {
            assert!(
                frame["result"]["structuredContent"]["sources"].is_array(),
                "{line}"
            );
        }
    }
    assert_eq!(ids, [1, 2]);
    drop(stdin);
    assert!(child.wait().unwrap().success());
}

/// The MCP server never uses the network (ADR 0004): it answers with networking denied (a new
/// network namespace, Linux only), semantic search included, and never downloads the model.
#[cfg(target_os = "linux")]
#[test]
fn the_server_answers_with_networking_denied_and_never_downloads() {
    let sandbox = Command::new("unshare").args(["-rn", "true"]).output();
    if !sandbox.is_ok_and(|o| o.status.success()) {
        eprintln!("skipped: `unshare -rn` can't make a network namespace here");
        return;
    }
    let home = TempDir::new().unwrap();
    let aigrep_home = TempDir::new().unwrap();
    let mut child = Command::new("unshare")
        .args(["-rn", env!("CARGO_BIN_EXE_aigrep-mcp")])
        // Only these variables: no real harness store leaks in.
        .env_clear()
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("HOME", home.path())
        .env("AIGREP_HOME", aigrep_home.path())
        .env("TZ", "UTC")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    for f in [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"1"}}}"#,
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"search_sessions","arguments":{"query":"rate limit"}}}"#,
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"search_sessions","arguments":{"query":"rate limit","mode":"semantic"}}}"#,
    ] {
        writeln!(stdin, "{f}").unwrap();
    }
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut out = String::new();
    for _ in 0..3 {
        stdout.read_line(&mut out).unwrap();
    }
    drop(stdin);
    child.wait().unwrap();
    let frames: Vec<serde_json::Value> = out
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let by_id = |id: i64| {
        frames
            .iter()
            .find(|f| f["id"] == id)
            .unwrap_or_else(|| panic!("no answer to {id}: {out}"))
    };
    assert_eq!(by_id(2)["result"]["isError"], false, "{out}");
    let semantic = &by_id(3)["result"];
    assert_eq!(semantic["isError"], true, "{out}");
    assert!(
        semantic.to_string().contains("aigrep index --semantic"),
        "{out}"
    );
    assert!(!aigrep_home.path().join("semantic").exists());
}
