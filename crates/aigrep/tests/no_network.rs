//! aigrep never uses the network, except when you run `aigrep index --semantic` and confirm the
//! model download (ADR 0004): every other command runs, and succeeds, with networking denied.
//! Linux only: the commands run in a new network namespace (`unshare -rn`), which has no
//! network at all, not even loopback.

#![cfg(target_os = "linux")]

mod serve;

use std::collections::BTreeMap;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use serve::{Reply, Server};

/// Whether this machine lets an unprivileged user make a network namespace.
fn sandbox_works() -> bool {
    Command::new("unshare")
        .args(["-rn", "true"])
        .output()
        .is_ok_and(|o| o.status.success())
}

fn offline(aigrep_home: &Path, manifest: &Path, args: &[&str]) -> Output {
    let home = Path::new(env!("CARGO_MANIFEST_DIR")).join("../aigrep-core/tests/fixtures/cla/home");
    let mut command = Command::new("unshare");
    command
        .args(["-rn", env!("CARGO_BIN_EXE_aigrep")])
        .args(args)
        // Only these variables: no real harness store leaks in.
        .env_clear()
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("HOME", home)
        .env("AIGREP_HOME", aigrep_home)
        .env("AIGREP_SEMANTIC_MODELS", manifest)
        .env("TZ", "UTC")
        .stdin(Stdio::null());
    command.output().expect("unshare runs")
}

#[test]
fn every_command_but_the_model_download_runs_with_networking_denied() {
    if !sandbox_works() {
        eprintln!("skipped: `unshare -rn` can't make a network namespace here");
        return;
    }
    let asset = serve::tiny_asset("english", "v1");
    let server = Server::start(BTreeMap::from([(
        "/english.tar".into(),
        Reply::Body(asset.clone()),
    )]));
    let scratch = tempfile::TempDir::new().unwrap();
    let manifest = serve::manifest(
        scratch.path(),
        &[serve::pinned(
            "english",
            &server.url("/english.tar"),
            &asset,
        )],
    );
    let aigrep_home = tempfile::TempDir::new().unwrap();
    let run = |args: &[&str]| offline(aigrep_home.path(), &manifest, args);

    // The sandbox really denies the network: the one command that uses it fails in it.
    let out = run(&["index", "--semantic", "--yes"]);
    assert_eq!(
        out.status.code(),
        Some(1),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stderr).contains("download failed"));
    assert!(server.requests().is_empty());

    let tiny = serve::tiny_model();
    let tiny = tiny.to_str().unwrap();
    for args in [
        &["--version"][..],
        &["--help"],
        &["index", "--help"],
        &["init", "zsh"],
        &["index"],
        &["index", "--rebuild"],
        &["sources"],
        &["sources", "--json"],
        &["rate limit"],
        &["rate limit", "--json", "--role", "user"],
        &["--mode", "regex", "rate.limit"],
        &["--mode", "fuzzy", "rate limt"],
        &["--file", "src/client.ts"],
        // A model file fetched by hand needs no network.
        &["index", "--semantic", "--semantic-model", tiny],
        &["index", "--semantic"],
        &["--mode", "semantic", "rate limit"],
        &["--mode", "semantic", "rate limit", "--json"],
        &["index", "--rebuild"],
        &["sources", "--json"],
        &["index", "--no-semantic"],
        &["index", "--no-semantic"],
    ] {
        let out = run(args);
        assert!(
            out.status.success(),
            "{args:?} failed offline: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    assert!(server.requests().is_empty());
}
