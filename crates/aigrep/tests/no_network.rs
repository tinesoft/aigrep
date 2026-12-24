//! aigrep never uses the network, except when you run `aigrep index --semantic` and confirm the
//! model download (ADR 0004): every other command runs, and succeeds, with networking denied.
//! Linux only: the commands run in a new network namespace (`unshare -rn`), which has no
//! network at all, not even loopback. The TUI runs there too, through its test harness.
//!
//! Where unprivileged namespaces are blocked (Ubuntu's AppArmor restriction), the tests skip,
//! except on CI (`CI` set), where they fail: CI must run them (`.github/workflows/ci.yml` lifts
//! the restriction).

#![cfg(target_os = "linux")]

mod common;
mod serve;

use std::collections::BTreeMap;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use aigrep::app::Screen;
use common::{Harness, Semantic};
use ratatui::crossterm::event::KeyCode;
use serve::{Reply, Server};

/// Whether this machine lets an unprivileged user make a network namespace; on CI, it must.
fn sandbox_works() -> bool {
    let works = Command::new("unshare")
        .args(["-rn", "true"])
        .output()
        .is_ok_and(|o| o.status.success());
    assert!(
        works || std::env::var_os("CI").is_none(),
        "`unshare -rn` can't make a network namespace on CI: the no-network guard must run there"
    );
    if !works {
        eprintln!("skipped: `unshare -rn` can't make a network namespace here");
    }
    works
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

/// Set inside the sandbox, for [`tui_inside_the_sandbox`].
const INSIDE: &str = "AIGREP_TEST_NO_NETWORK";

#[test]
fn the_tui_runs_with_networking_denied() {
    if !sandbox_works() {
        return;
    }
    // This test binary again, in the sandbox, running only the TUI half.
    let out = Command::new("unshare")
        .arg("-rn")
        .arg(std::env::current_exe().unwrap())
        .args([
            "tui_inside_the_sandbox",
            "--exact",
            "--ignored",
            "--test-threads=1",
        ])
        .env(INSIDE, "1")
        .stdin(Stdio::null())
        .output()
        .expect("unshare runs");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && stdout.contains("1 passed"),
        "{stdout}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// The TUI with semantic search on, every screen a user reaches while searching. Run by
/// [`the_tui_runs_with_networking_denied`] in the sandbox; alone, it proves nothing.
#[test]
#[ignore = "run in the sandbox by the_tui_runs_with_networking_denied"]
fn tui_inside_the_sandbox() {
    if std::env::var_os(INSIDE).is_some() {
        // Really no network: not even loopback.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        assert!(std::net::TcpStream::connect(listener.local_addr().unwrap()).is_err());
    }
    // A background indexer builds the index and embeds it while the App runs.
    let mut h = Harness::live_semantic();
    // An empty index is wholly covered too: also wait until it holds sessions.
    let ready = |h: &mut Harness| {
        let screen = h.screen();
        h.app.screen() == Screen::Start
            && !screen.contains("indexed 0 harnesses")
            && screen.contains("semantic · tiny-test ")
    };
    assert!(h.tick_until(60, ready), "{}", h.screen());
    for _ in 0..3 {
        h.key(KeyCode::Tab);
    }
    h.search("rate limit");
    assert_eq!(h.app.mode(), aigrep_core::MatchMode::Semantic);
    assert!(h.screen().contains("hits"), "{}", h.screen());
    h.key(KeyCode::Char('v'));
    assert!(h.screen().contains("hit 1/"), "{}", h.screen());
    h.key(KeyCode::Esc);
    let mut h = Harness::semantic(Semantic::Covered);
    h.key(KeyCode::Esc);
    h.key(KeyCode::Char('s'));
    assert!(h.screen().contains("semantic"), "{}", h.screen());
}
