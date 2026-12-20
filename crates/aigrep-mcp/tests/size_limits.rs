//! Spec §3 size limits: on the perf corpus (5k Sessions), every tool's result at its maximum
//! `limit` stays under 40,000 characters of text and 150,000 characters in total.
//!
//! Indexing the corpus wants an optimised build:
//! `cargo test --release -p aigrep-mcp --test size_limits`. `AIGREP_PERF_DIR` keeps and reuses
//! the corpus and its index, as the perf tests do.

#[path = "../../aigrep-core/tests/common/synth.rs"]
mod synth;

mod common;

use std::path::PathBuf;

use aigrep_core::Env;
use aigrep_mcp::Server;
use common::{text_of, TestClock};
use rmcp::model::{
    CallToolRequestParams, CallToolResult, ClientCapabilities, ClientConfig, Implementation,
};
use rmcp::service::RunningService;
use rmcp::{RoleClient, ServiceExt};
use serde_json::{json, Value};
use tempfile::TempDir;

const MAX_TEXT: usize = 40_000;
const MAX_TOTAL: usize = 150_000;

/// A client connected to a server on the perf corpus, its index up to date.
struct Corpus {
    client: RunningService<RoleClient, ClientConfig>,
    env: Env,
    _tmp: TempDir,
}

impl Corpus {
    async fn open() -> Self {
        let tmp = TempDir::new().unwrap();
        let dir =
            std::env::var_os("AIGREP_PERF_DIR").map_or(tmp.path().to_path_buf(), PathBuf::from);
        let (home, index) = (dir.join("home"), dir.join("index"));
        if !home.join(".claude").exists() {
            synth::generate(&home);
        }
        let env = Env::new(
            home.clone(),
            home.join(".local/share"),
            [("AIGREP_HOME".to_string(), index.display().to_string())],
        );
        let server = Server::new(env.clone(), TestClock::new());
        let (server_io, client_io) = tokio::io::duplex(1 << 22);
        let serving = server.clone();
        tokio::spawn(async move {
            if let Ok(running) = serving.serve(server_io).await {
                let _ = running.waiting().await;
            }
        });
        let client = ClientConfig::new(
            ClientCapabilities::default(),
            Implementation::new("size-limits", "1.0"),
        )
        .serve(client_io)
        .await
        .unwrap();
        server.start_background_rescan().await.unwrap();
        Corpus {
            client,
            env,
            _tmp: tmp,
        }
    }

    async fn call(&self, name: &str, args: Value) -> CallToolResult {
        let Value::Object(map) = args else {
            panic!("arguments are an object")
        };
        let params = CallToolRequestParams::new(name.to_string()).with_arguments(map);
        self.client.call_tool(params).await.unwrap()
    }
}

/// Checks the limits, and returns the result's `structuredContent`.
fn assert_within_limits(name: &str, result: &CallToolResult) -> Value {
    assert_ne!(result.is_error, Some(true), "{name}: {}", text_of(result));
    let text = text_of(result).chars().count();
    let total = serde_json::to_string(result).unwrap().chars().count();
    eprintln!("{name}: {text} characters of text, {total} in total");
    assert!(text < MAX_TEXT, "{name}: {text} characters of text");
    assert!(total < MAX_TOTAL, "{name}: {total} characters in total");
    result.structured_content.clone().unwrap()
}

#[tokio::test(flavor = "multi_thread")]
#[cfg_attr(
    debug_assertions,
    ignore = "indexing 5k sessions needs an optimised build: cargo test --release --test size_limits"
)]
async fn every_tool_at_its_maximum_limit_stays_within_the_size_limits() {
    let corpus = Corpus::open().await;

    let out = assert_within_limits(
        "list_sources",
        &corpus.call("list_sources", json!({})).await,
    );
    assert_eq!(
        out["sources"].as_array().unwrap().len(),
        aigrep_core::adapters::registry().len(),
        "every harness"
    );

    // project-00 is the busiest project of the corpus.
    let result = corpus
        .call(
            "sessions_for_file",
            json!({ "path": "/work/project-00/Cargo.toml", "limit": 100 }),
        )
        .await;
    let out = assert_within_limits("sessions_for_file", &result);
    assert_eq!(
        out["sessions"].as_array().unwrap().len(),
        100,
        "a full page"
    );

    // read_session at its maximum limit, on each of those Sessions.
    let mut longest = 0;
    for s in out["sessions"].as_array().unwrap() {
        let args = json!({ "session": s["session"], "limit": 200 });
        let read = assert_within_limits("read_session", &corpus.call("read_session", args).await);
        longest = longest.max(read["messages"].as_array().unwrap().len());
    }
    eprintln!("read_session: at most {longest} messages a page");

    // "the" hits nearly every Message, long tool results included: the largest page.
    let args = json!({ "text": "the", "limit": 50, "hitsPerSession": 10 });
    let out = assert_within_limits(
        "search_sessions",
        &corpus.call("search_sessions", args).await,
    );
    assert_eq!(out["sessions"].as_array().unwrap().len(), 50, "a full page");

    // The same page by meaning: every Hit also carries its similarity. The tiny test model
    // embeds the Query; the Messages get hashed vectors, so embedding 5k Sessions stays quick
    // (the server finds none missing).
    let mut core = aigrep_core::Aigrep::open(corpus.env.clone()).unwrap();
    let tiny = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../aigrep-core/tests/fixtures/semantic/tiny");
    let id = core.install_semantic_model(&tiny).unwrap().id;
    core.embed_missing_with(&Hashed(id), &mut |_, _| {})
        .unwrap();
    let args = json!({ "text": "the", "mode": "semantic", "limit": 50, "hitsPerSession": 10 });
    let out = assert_within_limits(
        "search_sessions semantic",
        &corpus.call("search_sessions", args).await,
    );
    assert_eq!(out["sessions"].as_array().unwrap().len(), 50, "a full page");
    assert!(
        out["sessions"][0]["hits"]
            .as_array()
            .unwrap()
            .iter()
            .any(|h| h["similarity"].is_number()),
        "{out:#}"
    );
}

/// A stand-in Semantic model: a pseudo-random unit vector per text, from its hash (as in
/// aigrep-core's perf test).
struct Hashed(String);

impl aigrep_core::semantic::Vectorizer for Hashed {
    fn id(&self) -> &str {
        &self.0
    }

    fn embed(&self, texts: &[&str]) -> aigrep_core::Result<Vec<Vec<f32>>> {
        Ok(texts
            .iter()
            .map(|text| {
                let mut x = text.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
                    (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
                }) | 1;
                let v: Vec<f32> = (0..384)
                    .map(|_| {
                        x ^= x << 13;
                        x ^= x >> 7;
                        x ^= x << 17;
                        (x >> 40) as f32 / (1u64 << 24) as f32 - 0.5
                    })
                    .collect();
                let norm = v.iter().map(|a| a * a).sum::<f32>().sqrt();
                v.into_iter().map(|a| a / norm).collect()
            })
            .collect())
    }
}
