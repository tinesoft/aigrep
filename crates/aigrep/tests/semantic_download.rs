//! `aigrep index --semantic` downloads the Semantic model on explicit request (ADR 0004), here
//! from a local HTTP server standing in for aigrep's GitHub release: the pinned models are
//! replaced with tiny ones through `AIGREP_SEMANTIC_MODELS`. No test reaches the internet.

mod serve;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serve::{Reply, Server};

/// A machine: a home holding the Claude Code fixture, an `AIGREP_HOME`, and the pinned models.
struct Machine {
    home: PathBuf,
    aigrep_home: tempfile::TempDir,
    scratch: tempfile::TempDir,
    manifest: PathBuf,
}

impl Machine {
    fn new(models: &[serde_json::Value]) -> Machine {
        let scratch = tempfile::TempDir::new().unwrap();
        let manifest = serve::manifest(scratch.path(), models);
        Machine {
            home: Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../aigrep-core/tests/fixtures/cla/home"),
            aigrep_home: tempfile::TempDir::new().unwrap(),
            scratch,
            manifest,
        }
    }

    /// A new aigrep version pinning `models`.
    fn pin(&mut self, models: &[serde_json::Value]) {
        self.manifest = serve::manifest(self.scratch.path(), models);
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = self.program(env!("CARGO_BIN_EXE_aigrep"));
        command.args(args);
        command
    }

    /// `program` with this machine's environment.
    fn program(&self, program: &str) -> Command {
        let mut command = Command::new(program);
        // Only these variables: no real harness store, and no proxy, leaks in.
        command
            .env_clear()
            .env("PATH", std::env::var("PATH").unwrap_or_default())
            .env("HOME", &self.home)
            .env("AIGREP_HOME", self.aigrep_home.path())
            .env("AIGREP_SEMANTIC_MODELS", &self.manifest)
            .env("TZ", "UTC")
            .stdin(Stdio::null());
        command
    }

    fn run(&self, args: &[&str]) -> Output {
        self.command(args).output().expect("binary runs")
    }

    fn installed(&self) -> Vec<String> {
        let mut ids: Vec<String> = std::fs::read_dir(self.aigrep_home.path().join("semantic"))
            .map(|entries| {
                entries
                    .map(|e| e.unwrap().file_name().into_string().unwrap())
                    .collect()
            })
            .unwrap_or_default();
        ids.sort();
        ids
    }

    /// `sources --json`'s `semantic` object.
    fn semantic(&self) -> serde_json::Value {
        let out = self.run(&["sources", "--json"]);
        assert!(out.status.success());
        let first = String::from_utf8(out.stdout).unwrap();
        let line: serde_json::Value = serde_json::from_str(first.lines().next().unwrap()).unwrap();
        line["semantic"].clone()
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A server with the english and multilingual tiny models, each behind a GitHub-like redirect,
/// and the pinned entries pointing at them.
fn release(english_notice: &str) -> (Server, Vec<serde_json::Value>) {
    let english = serve::tiny_asset("english", english_notice);
    let multilingual = serve::tiny_asset("multilingual", "v1");
    let server = Server::start(BTreeMap::from([
        (
            "/release/english.tar".into(),
            Reply::Redirect("/objects/english.tar".into()),
        ),
        ("/objects/english.tar".into(), Reply::Body(english.clone())),
        (
            "/release/multilingual.tar".into(),
            Reply::Redirect("/objects/multilingual.tar".into()),
        ),
        (
            "/objects/multilingual.tar".into(),
            Reply::Body(multilingual.clone()),
        ),
    ]));
    let models = vec![
        serve::pinned("english", &server.url("/release/english.tar"), &english),
        serve::pinned(
            "multilingual",
            &server.url("/release/multilingual.tar"),
            &multilingual,
        ),
    ];
    (server, models)
}

#[test]
fn index_semantic_yes_downloads_the_english_model_and_embeds_the_index() {
    let (server, models) = release("v1");
    let m = Machine::new(&models);
    let out = m.run(&["index", "--semantic", "--yes"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let stderr = text(&out.stderr);
    // It says what it downloads, how much, and from where.
    assert!(stderr.contains("english Semantic model"), "{stderr}");
    assert!(stderr.contains("aigrep-tests/tiny-english"), "{stderr}");
    assert!(stderr.contains(" KB from 127.0.0.1"), "{stderr}");
    let stdout = text(&out.stdout);
    assert!(stdout.starts_with("indexed · "), "{stdout}");
    assert!(stdout.contains("semantic model english · "), "{stdout}");
    assert_eq!(
        server.requests(),
        ["/release/english.tar", "/objects/english.tar"]
    );
    assert_eq!(m.installed(), ["english"]);
    assert_eq!(m.semantic()["model"], "english");
    assert_eq!(m.semantic()["coverage"], 1.0);

    // Already there: nothing to download, nothing asked.
    let out = m.run(&["index", "--semantic"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(server.requests().len(), 2);
}

#[test]
fn without_a_terminal_and_without_yes_it_refuses_rather_than_downloads() {
    let (server, models) = release("v1");
    let m = Machine::new(&models);
    for args in [
        &["index", "--semantic"][..],
        &["index", "--semantic", "--semantic-model", "multilingual"],
    ] {
        let out = m.run(args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        let stderr = text(&out.stderr);
        assert!(stderr.contains(" KB from 127.0.0.1"), "{stderr}");
        assert!(stderr.contains("--yes"), "{stderr}");
        assert!(out.stdout.is_empty());
    }
    assert!(server.requests().is_empty());
    assert!(m.installed().is_empty());
}

#[test]
fn the_prompt_names_both_models_and_their_sizes() {
    let (_server, models) = release("v1");
    let m = Machine::new(&models);
    let stderr = text(&m.run(&["index", "--semantic"]).stderr);
    assert!(stderr.contains("aigrep-tests/tiny-english"), "{stderr}");
    assert!(
        stderr.contains("--semantic-model multilingual: aigrep-tests/tiny-multilingual, "),
        "{stderr}"
    );
}

#[test]
fn semantic_model_multilingual_switches_models_and_recomputes_every_vector() {
    let (server, models) = release("v1");
    let m = Machine::new(&models);
    assert!(m.run(&["index", "--semantic", "--yes"]).status.success());
    let out = m.run(&[
        "index",
        "--semantic",
        "--semantic-model",
        "multilingual",
        "--yes",
    ]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(text(&out.stdout).contains("semantic model multilingual · "));
    assert_eq!(m.installed(), ["multilingual"]);
    assert_eq!(m.semantic()["model"], "multilingual");
    assert_eq!(m.semantic()["coverage"], 1.0);
    assert!(server
        .requests()
        .contains(&"/objects/multilingual.tar".to_string()));

    // `index --semantic` alone keeps the model chosen.
    let before = server.requests().len();
    assert!(m.run(&["index", "--semantic"]).status.success());
    assert_eq!(server.requests().len(), before);
    assert_eq!(m.installed(), ["multilingual"]);
}

#[test]
fn a_corrupt_download_keeps_nothing_and_the_model_before_stays() {
    let (server, mut models) = release("v1");
    let m = Machine::new(&models);
    assert!(m.run(&["index", "--semantic", "--yes"]).status.success());
    models[1]["asset"]["sha256"] = "0".repeat(64).into();
    let m = Machine {
        manifest: serve::manifest(m.scratch.path(), &models),
        ..m
    };
    let out = m.run(&[
        "index",
        "--semantic",
        "--semantic-model",
        "multilingual",
        "--yes",
    ]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        text(&out.stderr).contains("checksum"),
        "{}",
        text(&out.stderr)
    );
    assert!(server
        .requests()
        .contains(&"/objects/multilingual.tar".to_string()));
    assert_eq!(m.installed(), ["english"], "no temp file, no half install");
    assert_eq!(m.semantic()["model"], "english");
    assert_eq!(m.semantic()["coverage"], 1.0);
}

#[test]
fn a_download_holding_another_model_keeps_nothing_and_the_model_before_stays() {
    let (_server, models) = release("v1");
    let m = Machine::new(&models);
    assert!(m.run(&["index", "--semantic", "--yes"]).status.success());
    // The multilingual asset, checksum and all, turns out to hold a model with another id.
    let wrong = serve::tiny_asset("other", "v1");
    let server = Server::start(BTreeMap::from([(
        "/multilingual.tar".into(),
        Reply::Body(wrong.clone()),
    )]));
    let m = Machine {
        manifest: serve::manifest(
            m.scratch.path(),
            &[
                models[0].clone(),
                serve::pinned("multilingual", &server.url("/multilingual.tar"), &wrong),
            ],
        ),
        ..m
    };
    let out = m.run(&[
        "index",
        "--semantic",
        "--semantic-model",
        "multilingual",
        "--yes",
    ]);
    assert_eq!(out.status.code(), Some(1));
    let stderr = text(&out.stderr);
    assert!(
        stderr.contains("holds the Semantic model `other`, not `multilingual`: nothing kept"),
        "{stderr}"
    );
    assert_eq!(m.installed(), ["english"]);
    assert_eq!(m.semantic()["model"], "english");
    assert_eq!(m.semantic()["coverage"], 1.0);
}

#[test]
fn a_newer_pinned_model_is_announced_and_asked_for_again_never_fetched_silently() {
    let (_old, models) = release("v1");
    let mut m = Machine::new(&models);
    assert!(m.run(&["index", "--semantic", "--yes"]).status.success());

    // The next aigrep version pins a newer english model.
    let (server, models) = release("v2");
    m.pin(&models);
    for args in [
        &["index"][..],
        &["--mode", "semantic", "rate limit"],
        &["index", "--rebuild"],
    ] {
        let out = m.run(args);
        assert!(out.status.success(), "{args:?}: {}", text(&out.stderr));
        let stderr = text(&out.stderr);
        assert!(
            stderr.contains("a newer english Semantic model")
                && stderr.contains("aigrep index --semantic"),
            "{args:?}: {stderr}"
        );
    }
    let out = m.run(&["index", "--semantic"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(text(&out.stderr).contains("a newer english Semantic model"));
    assert!(server.requests().is_empty(), "never fetched silently");

    let out = m.run(&["index", "--semantic", "--yes"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(server.requests().len(), 2);
    assert_eq!(m.semantic()["coverage"], 1.0);
    let out = m.run(&["index"]);
    assert!(
        !text(&out.stderr).contains("newer"),
        "{}",
        text(&out.stderr)
    );
}

#[test]
fn no_semantic_deletes_the_model_and_every_vector() {
    let (_server, models) = release("v1");
    let m = Machine::new(&models);
    assert!(m.run(&["index", "--semantic", "--yes"]).status.success());
    let out = m.run(&["index", "--no-semantic"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(
        text(&out.stdout).starts_with("semantic search off · deleted the english Semantic model")
    );
    assert!(m.installed().is_empty());
    assert_eq!(m.semantic(), serde_json::Value::Null);
    let out = m.run(&["--mode", "semantic", "rate limit"]);
    assert_eq!(out.status.code(), Some(2));

    let out = m.run(&["index", "--no-semantic"]);
    assert!(out.status.success());
    assert_eq!(text(&out.stdout), "semantic search is already off\n");
}

#[test]
fn rebuild_keeps_semantic_search_on_and_recomputes_without_downloading() {
    let (server, models) = release("v1");
    let m = Machine::new(&models);
    assert!(m.run(&["index", "--semantic", "--yes"]).status.success());
    let requests = server.requests().len();
    let out = m.run(&["index", "--rebuild"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let stdout = text(&out.stdout);
    assert!(stdout.starts_with("rebuilt · 3 files read"), "{stdout}");
    assert!(stdout.contains("semantic model english · "), "{stdout}");
    assert!(!stdout.contains(" 0 messages embedded"), "{stdout}");
    assert_eq!(m.semantic()["coverage"], 1.0);
    assert_eq!(server.requests().len(), requests);
}

#[cfg(target_os = "linux")]
#[test]
fn the_model_stays_in_the_data_dir_with_the_index_in_the_cache_dir() {
    let (_server, models) = release("v1");
    let m = Machine::new(&models);
    let home = tempfile::TempDir::new().unwrap();
    std::fs::create_dir_all(home.path().join(".aigrep")).unwrap();
    std::fs::write(
        home.path().join(".aigrep/config.toml"),
        "[index]\nlocation = \"cache\"\n",
    )
    .unwrap();
    let out = m
        .command(&["index", "--semantic", "--yes"])
        .env("HOME", home.path())
        .env_remove("AIGREP_HOME")
        .env("XDG_DATA_HOME", home.path().join("data"))
        .env("XDG_CACHE_HOME", home.path().join("cache"))
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(home.path().join("cache/aigrep/index.db").is_file());
    assert!(home
        .path()
        .join("data/aigrep/semantic/english/manifest.json")
        .is_file());
    assert!(!home.path().join("cache/aigrep/semantic").exists());
}

/// Runs `aigrep <args>` on a terminal (util-linux `script`), typing `answer`; `None` without
/// `script`.
#[cfg(target_os = "linux")]
fn on_a_terminal(m: &Machine, args: &[&str], answer: &str) -> Option<(i32, String)> {
    use std::io::{Read, Write};
    if Command::new("script").arg("--version").output().is_err() {
        eprintln!("skipped: no util-linux `script`");
        return None;
    }
    let line = std::iter::once(env!("CARGO_BIN_EXE_aigrep"))
        .chain(args.iter().copied())
        .map(|a| format!("'{a}'"))
        .collect::<Vec<_>>()
        .join(" ");
    let mut child = m
        .program("script")
        .args(["-qec", &line, "/dev/null"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(answer.as_bytes())
        .unwrap();
    let mut screen = String::new();
    child
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut screen)
        .unwrap();
    let status = child.wait().unwrap();
    Some((status.code().unwrap_or(-1), screen))
}

#[cfg(target_os = "linux")]
#[test]
fn on_a_terminal_it_asks_and_downloads_only_on_yes() {
    let (server, models) = release("v1");
    let m = Machine::new(&models);
    let Some((code, screen)) = on_a_terminal(&m, &["index", "--semantic"], "n\n") else {
        return;
    };
    assert_eq!(code, 1, "{screen}");
    assert!(screen.contains("KB from 127.0.0.1? [y/N]"), "{screen}");
    assert!(screen.contains("nothing downloaded"), "{screen}");
    assert!(server.requests().is_empty());
    assert!(m.installed().is_empty());

    let (code, screen) = on_a_terminal(&m, &["index", "--semantic"], "y\n").unwrap();
    assert_eq!(code, 0, "{screen}");
    assert!(screen.contains("semantic model english · "), "{screen}");
    assert_eq!(m.installed(), ["english"]);
}

#[test]
fn an_unknown_model_name_that_is_no_file_exits_2_naming_the_choices() {
    let (server, models) = release("v1");
    let m = Machine::new(&models);
    let out = m.run(&["index", "--semantic", "--semantic-model", "englsh"]);
    assert_eq!(out.status.code(), Some(2));
    let stderr = text(&out.stderr);
    assert!(
        stderr.contains("no Semantic model `englsh`: english, multilingual, or a model file"),
        "{stderr}"
    );
    assert!(server.requests().is_empty());
}
