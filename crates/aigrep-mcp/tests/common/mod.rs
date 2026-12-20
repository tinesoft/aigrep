//! The in-process test server every tool test uses: a [`Server`] on a private copy of the
//! aigrep-core fixture corpus, driven by an `rmcp` client over an in-memory duplex.
//!
//! ```ignore
//! let h = TestServer::start().await;           // every fixture, startup rescan finished
//! let out = h.call_ok("list_sources", json!({})).await; // not an error, matches outputSchema
//! insta::assert_snapshot!(out.text);
//! h.assert_stores_unchanged();
//! ```
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Once};
use std::time::SystemTime;

use aigrep_core::Env;
use aigrep_mcp::{Clock, Server};
use chrono::{DateTime, Duration, Utc};
use rmcp::model::{
    CallToolRequestParams, CallToolResult, ClientCapabilities, ClientConfig, Implementation,
    MetaObject, RequestMetaObject, Tool,
};
use rmcp::service::RunningService;
use rmcp::{RoleClient, ServiceExt};
use serde_json::Value;
use tempfile::TempDir;
use tokio::task::JoinHandle;

/// A clock the test moves by hand. Starts at the real "now", because the core stamps store
/// checks with the real time.
#[derive(Clone)]
pub struct TestClock(Arc<Mutex<DateTime<Utc>>>);

impl TestClock {
    pub fn new() -> Self {
        TestClock(Arc::new(Mutex::new(Utc::now())))
    }

    pub fn advance(&self, by: Duration) {
        *self.0.lock().unwrap() += by;
    }
}

impl Default for TestClock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for TestClock {
    fn now(&self) -> DateTime<Utc> {
        *self.0.lock().unwrap()
    }
}

/// The fake secrets planted in the `secrets` fixture (random; not real credentials).
pub const PLANTED_SECRETS: [&str; 3] = [
    "ghp_bY6eNZV0oEhTzxePtzPeV0RFSWNAO9kndyTZ",
    "ghp_eJGSSuZoaI0pNbmzNeN6vtVu8JfWJ7pq3wET",
    "Q4yWzSDWQwzSuL8tJNonKSf6e5vX",
];

/// The transcript of the `secrets` fixture's Session, under the home.
pub const VAULT: &str = ".claude/projects/-tmp-vault/55555555-5555-4555-8555-555555555555.jsonl";

/// A private copy of fixture homes plus an empty `AIGREP_HOME`.
pub struct Fixture {
    pub home: TempDir,
    pub aigrep_home: TempDir,
}

impl Fixture {
    /// One home holding every harness fixture.
    pub fn all() -> Self {
        Self::of(
            &fixture_codes()
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
        )
    }

    /// One home holding the fixtures of these harnesses, e.g. `Fixture::of(&["cla"])`.
    pub fn of(codes: &[&str]) -> Self {
        let fx = Fixture {
            home: TempDir::new().unwrap(),
            aigrep_home: TempDir::new().unwrap(),
        };
        for code in codes {
            copy_tree(&fixture_root().join(code).join("home"), fx.home.path());
        }
        fx
    }

    /// Appends `line` (a JSON record, or not) to the file at `path` under the home.
    pub fn append(&self, path: &str, line: &str) {
        use std::io::Write as _;
        let mut file = fs::OpenOptions::new()
            .append(true)
            .open(self.home.path().join(path))
            .unwrap();
        writeln!(file, "{line}").unwrap();
    }

    /// Installs the tiny test Semantic model under `AIGREP_HOME`, as `aigrep index --semantic
    /// --semantic-model <path>` does, without embedding anything.
    pub fn install_semantic_model(&self) {
        let mut core = aigrep_core::Aigrep::open(self.env()).unwrap();
        core.install_semantic_model(&fixture_root().join("semantic/tiny"))
            .unwrap();
    }

    /// The folder Semantic models are installed in (absent until one is).
    pub fn semantic_dir(&self) -> PathBuf {
        self.env().semantic_dir()
    }

    /// Writes `config.toml` where the server reads it (`AIGREP_HOME`).
    pub fn write_config(&self, toml: &str) {
        fs::write(self.aigrep_home.path().join("config.toml"), toml).unwrap();
    }

    /// The environment the server sees: the fixture home and `AIGREP_HOME`, nothing else.
    pub fn env(&self) -> Env {
        Env::new(
            self.home.path().to_path_buf(),
            self.home.path().join(".local/share"),
            [(
                "AIGREP_HOME".to_string(),
                self.aigrep_home.path().display().to_string(),
            )],
        )
    }

    /// [`Fixture::env`] plus `vars`, e.g. the Session id a Harness exports to its MCP servers.
    pub fn env_with(&self, vars: &[(&str, &str)]) -> Env {
        let mut all = vec![(
            "AIGREP_HOME".to_string(),
            self.aigrep_home.path().display().to_string(),
        )];
        all.extend(vars.iter().map(|(k, v)| (k.to_string(), v.to_string())));
        Env::new(
            self.home.path().to_path_buf(),
            self.home.path().join(".local/share"),
            all,
        )
    }

    /// Kind, size, mtime and content hash of every file and directory under the home: what
    /// the read-only guard compares.
    pub fn stores(&self) -> BTreeMap<PathBuf, StoreEntry> {
        tree(self.home.path())
    }
}

/// A connected client and server on a [`Fixture`].
pub struct TestServer {
    pub client: RunningService<RoleClient, ClientConfig>,
    pub fixture: Fixture,
    pub clock: TestClock,
    stores_before: BTreeMap<PathBuf, StoreEntry>,
    startup_rescan: Option<JoinHandle<()>>,
}

impl TestServer {
    /// Every fixture, with the startup rescan finished.
    pub async fn start() -> Self {
        Self::on(Fixture::all()).await
    }

    /// [`TestServer::start`] on `fixture`.
    pub async fn on(fixture: Fixture) -> Self {
        let mut h = Self::connect(fixture, TestClock::new(), "test-client").await;
        h.wait_for_startup_rescan().await;
        h
    }

    /// Connects a client named `client_name` without waiting for the startup rescan.
    pub async fn connect(fixture: Fixture, clock: TestClock, client_name: &str) -> Self {
        Self::connect_with(fixture, clock, client_name, |env| env).await
    }

    /// [`TestServer::connect`], with the server's `Env` adjusted first (extra variables, …).
    pub async fn connect_with(
        fixture: Fixture,
        clock: TestClock,
        client_name: &str,
        env: impl FnOnce(Env) -> Env,
    ) -> Self {
        Self::connect_to(fixture, clock, client_name, |e, c| Server::new(env(e), c)).await
    }

    /// [`TestServer::connect`] to the server `server` builds from the fixture's `Env` and the
    /// clock (e.g. one with [`Server::with_adapters`]).
    pub async fn connect_to(
        fixture: Fixture,
        clock: TestClock,
        client_name: &str,
        server: impl FnOnce(Env, TestClock) -> Server,
    ) -> Self {
        utc();
        let stores_before = fixture.stores();
        let server = server(fixture.env(), clock.clone());
        let (server_io, client_io) = tokio::io::duplex(1 << 22);
        let serving = server.clone();
        tokio::spawn(async move {
            if let Ok(running) = serving.serve(server_io).await {
                let _ = running.waiting().await;
            }
        });
        let client = ClientConfig::new(
            ClientCapabilities::default(),
            Implementation::new(client_name, "1.0"),
        )
        .serve(client_io)
        .await
        .unwrap();
        let startup_rescan = Some(server.start_background_rescan());
        TestServer {
            client,
            fixture,
            clock,
            stores_before,
            startup_rescan,
        }
    }

    /// Waits until the rescan started when the client connected has finished.
    pub async fn wait_for_startup_rescan(&mut self) {
        if let Some(handle) = self.startup_rescan.take() {
            handle.await.unwrap();
        }
    }

    pub async fn tools(&self) -> Vec<Tool> {
        self.client.list_all_tools().await.unwrap()
    }

    pub async fn tool(&self, name: &str) -> Tool {
        self.tools()
            .await
            .into_iter()
            .find(|t| t.name == name)
            .unwrap_or_else(|| panic!("no tool `{name}`"))
    }

    /// Calls `name` with `args` (a JSON object), whatever the result.
    pub async fn call(&self, name: &str, args: Value) -> CallToolResult {
        self.call_with_meta(name, args, Value::Null).await
    }

    /// [`TestServer::call`] with `meta` (a JSON object) as the request's `_meta`.
    pub async fn call_with_meta(&self, name: &str, args: Value, meta: Value) -> CallToolResult {
        let mut params = CallToolRequestParams::new(name.to_string());
        if let Value::Object(map) = args {
            params = params.with_arguments(map);
        }
        if let Value::Object(map) = meta {
            params.meta = Some(RequestMetaObject(MetaObject(map)));
        }
        self.client.call_tool(params).await.unwrap()
    }

    /// Calls `name`, checks the result is not an error and that its `structuredContent`
    /// validates against the tool's `outputSchema`.
    pub async fn call_ok(&self, name: &str, args: Value) -> Output {
        let result = self.call(name, args).await;
        let text = text_of(&result);
        assert_ne!(result.is_error, Some(true), "{name} failed: {text}");
        let structured = result
            .structured_content
            .clone()
            .unwrap_or_else(|| panic!("{name} returned no structuredContent"));
        let tool = self.tool(name).await;
        let schema = tool
            .output_schema
            .unwrap_or_else(|| panic!("{name} has no outputSchema"));
        assert_valid(&Value::Object((*schema).clone()), &structured);
        Output { text, structured }
    }

    /// Calls `name` and checks the result is an `isError` result; returns its text.
    pub async fn call_err(&self, name: &str, args: Value) -> String {
        let result = self.call(name, args).await;
        let text = text_of(&result);
        assert_eq!(result.is_error, Some(true), "{name} succeeded: {text}");
        text
    }

    /// The read-only guard: no file or directory under the fixture home changed since the
    /// test server started (startup rescan included).
    pub fn assert_stores_unchanged(&self) {
        assert_eq!(self.stores_before, self.fixture.stores());
    }
}

/// A successful tool result.
pub struct Output {
    /// Every text block, joined.
    pub text: String,
    pub structured: Value,
}

pub fn text_of(result: &CallToolResult) -> String {
    result
        .content
        .iter()
        .filter_map(|c| c.as_text().map(|t| t.text.clone()))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Panics with every validation error when `value` does not match `schema`.
pub fn assert_valid(schema: &Value, value: &Value) {
    let validator = jsonschema::validator_for(schema).expect("a valid JSON Schema");
    let errors: Vec<String> = validator
        .iter_errors(value)
        .map(|e| format!("{} at {}", e, e.instance_path))
        .collect();
    assert!(errors.is_empty(), "{}\n{value:#}", errors.join("\n"));
}

/// Times print in UTC, as `TZ=UTC` makes the CLI tests print them.
fn utc() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| std::env::set_var("TZ", "UTC"));
}

fn fixture_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../aigrep-core/tests/fixtures")
}

fn fixture_codes() -> Vec<String> {
    let mut codes: Vec<String> = fs::read_dir(fixture_root())
        .unwrap()
        .map(|e| e.unwrap().path())
        // Fixture homes only: `semantic` holds the test model, not a store.
        .filter(|p| p.join("home").is_dir())
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    codes.sort();
    codes
}

/// Copies a fixture tree. SQLite stores are committed as SQL text (`<name>.db.sql`); the copy
/// holds the database built from it.
fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name().to_string_lossy().into_owned();
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &to.join(&name));
        } else if let Some(db) = name.strip_suffix(".sql") {
            let sql = fs::read_to_string(entry.path()).unwrap();
            let conn = rusqlite::Connection::open(to.join(db)).unwrap();
            conn.execute_batch(&sql).unwrap();
        } else {
            fs::copy(entry.path(), to.join(&name)).unwrap();
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct StoreEntry {
    dir: bool,
    size: u64,
    mtime: SystemTime,
    hash: u64,
}

fn tree(root: &Path) -> BTreeMap<PathBuf, StoreEntry> {
    let mut out = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(path) = stack.pop() {
        let meta = fs::symlink_metadata(&path).unwrap();
        let mut hasher = DefaultHasher::new();
        if meta.is_dir() {
            for entry in fs::read_dir(&path).unwrap() {
                stack.push(entry.unwrap().path());
            }
        } else {
            fs::read(&path).unwrap().hash(&mut hasher);
        }
        out.insert(
            path.strip_prefix(root).unwrap().to_path_buf(),
            StoreEntry {
                dir: meta.is_dir(),
                size: if meta.is_dir() { 0 } else { meta.len() },
                mtime: meta.modified().unwrap(),
                hash: hasher.finish(),
            },
        );
    }
    out
}
