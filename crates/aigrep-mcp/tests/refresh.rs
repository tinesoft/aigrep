//! Index refresh: when a tool call rescans, how long it waits, and what it says while
//! indexing is still under way.

mod common;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::{Duration as StdDuration, Instant};

use aigrep_core::adapters::{self, Adapter, Sink, StoreFile};
use aigrep_core::model::AdapterInfo;
use aigrep_core::Env;
use aigrep_mcp::Server;
use chrono::Duration;
use common::{Fixture, TestClock, TestServer};
use serde_json::json;

const WARNING: &str = "⚠ aigrep is still indexing; results may be incomplete.";

/// Claude Code's adapter, but each rescan's `discover` blocks until the gate opens. Counts
/// the rescans that reached it.
struct Slow {
    open: Mutex<bool>,
    gate: Condvar,
    rescans: AtomicUsize,
}

impl Slow {
    /// A gated adapter (closed when `open` is false) and the adapter list holding only it.
    fn new(open: bool) -> (&'static Slow, &'static [&'static dyn Adapter]) {
        let slow: &'static Slow = Box::leak(Box::new(Slow {
            open: Mutex::new(open),
            gate: Condvar::new(),
            rescans: AtomicUsize::new(0),
        }));
        let list: &'static [&'static dyn Adapter] = Box::leak(Box::new([slow as &dyn Adapter]));
        (slow, list)
    }

    fn open(&self) {
        *self.open.lock().unwrap() = true;
        self.gate.notify_all();
    }

    fn rescans(&self) -> usize {
        self.rescans.load(Ordering::SeqCst)
    }

    fn inner() -> &'static dyn Adapter {
        adapters::registry()[0]
    }
}

impl Adapter for Slow {
    fn info(&self) -> &'static AdapterInfo {
        Self::inner().info()
    }

    fn discover(&self, env: &Env) -> Vec<StoreFile> {
        self.rescans.fetch_add(1, Ordering::SeqCst);
        let open = self.open.lock().unwrap();
        // Bounded, so a failing test never hangs the runtime's shutdown.
        drop(
            self.gate
                .wait_timeout_while(open, StdDuration::from_secs(20), |open| !*open)
                .unwrap(),
        );
        Self::inner().discover(env)
    }

    fn read(&self, file: &StoreFile, env: &Env, out: &mut dyn Sink) {
        Self::inner().read(file, env, out)
    }
}

async fn connect(slow: &'static [&'static dyn Adapter], clock: TestClock) -> TestServer {
    TestServer::connect_to(Fixture::of(&["cla"]), clock, "test-client", |env, clock| {
        Server::with_adapters(env, clock, slow)
    })
    .await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cold_index_answers_after_two_seconds_and_says_it_is_still_indexing() {
    let (slow, list) = Slow::new(false);
    let h = connect(list, TestClock::new()).await;

    let started = Instant::now();
    let out = h.call_ok("list_sources", json!({})).await;
    let waited = started.elapsed();
    slow.open();

    assert!(waited >= StdDuration::from_millis(1900), "{waited:?}");
    assert!(waited < StdDuration::from_secs(4), "{waited:?}");
    assert_eq!(out.structured["indexing"], true);
    assert_eq!(out.structured["indexedAt"], serde_json::Value::Null);
    assert_eq!(out.structured["sources"][0]["sessions"], 0);
    assert!(out.text.starts_with(WARNING), "{}", out.text);
}

/// How long a call waits for a running rescan before it answers anyway.
const WAIT: StdDuration = StdDuration::from_secs(2);

// Paused time, on one thread: tokio's clock moves only while no `spawn_blocking` task (a
// rescan, a read) runs, so `waited` counts the time the call spent past the rescan, however
// busy the machine is. A call that sat out the whole wait would take `WAIT`.
#[tokio::test(start_paused = true)]
async fn a_call_during_a_running_rescan_waits_for_it() {
    let (slow, list) = Slow::new(false);
    let h = connect(list, TestClock::new()).await;

    let opener = std::thread::spawn(move || {
        std::thread::sleep(StdDuration::from_millis(300));
        slow.open();
    });
    let started = tokio::time::Instant::now();
    let out = h.call_ok("list_sources", json!({})).await;
    let waited = started.elapsed();
    opener.join().unwrap();

    assert!(
        waited < WAIT,
        "it answered once the rescan finished: {waited:?}"
    );
    assert_eq!(out.structured["indexing"], false);
    assert!(out.structured["indexedAt"].is_string());
    assert_eq!(out.structured["sources"][0]["sessions"], 3);
    assert!(!out.text.contains(WARNING), "{}", out.text);
    assert_eq!(slow.rescans(), 1, "the call joined the startup rescan");
}

#[tokio::test(flavor = "multi_thread")]
async fn only_one_rescan_runs_however_many_calls_wait_on_it() {
    let (slow, list) = Slow::new(false);
    let h = connect(list, TestClock::new()).await;

    let (a, b) = tokio::join!(
        h.call_ok("list_sources", json!({})),
        h.call_ok("list_sources", json!({}))
    );
    slow.open();

    assert_eq!(a.structured["indexing"], true);
    assert_eq!(b.structured["indexing"], true);
    assert_eq!(slow.rescans(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn no_rescan_within_thirty_seconds_of_the_last_one_then_a_call_starts_one() {
    let (slow, list) = Slow::new(true);
    let clock = TestClock::new();
    let mut h = connect(list, clock.clone()).await;
    h.wait_for_startup_rescan().await;
    assert_eq!(slow.rescans(), 1);

    clock.advance(Duration::seconds(29));
    let fresh = h.call_ok("list_sources", json!({})).await;
    assert_eq!(slow.rescans(), 1, "no rescan under 30 s");
    assert_eq!(fresh.structured["indexing"], false);

    clock.advance(Duration::seconds(2));
    let stale = h.call_ok("list_sources", json!({})).await;
    assert_eq!(slow.rescans(), 2, "a rescan once 30 s have passed");
    assert_eq!(
        stale.structured["indexing"], false,
        "it finished within the wait"
    );
    assert_ne!(stale.structured["indexedAt"], fresh.structured["indexedAt"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_startup_rescan_fails_no_call() {
    // An Index the server can read but not write: its rescan fails once a store changed.
    let fixture = Fixture::of(&["cla"]);
    let env = fixture.env().configured();
    aigrep_core::Aigrep::open(env.clone())
        .unwrap()
        .rescan(&mut |_| {})
        .unwrap();
    std::fs::remove_file(
        fixture
            .home
            .path()
            .join(".claude/projects/-tmp-gone/22222222-2222-4222-8222-222222222222.jsonl"),
    )
    .unwrap();
    let db = env.index_dir().join("index.db");
    let mut readonly = std::fs::metadata(&db).unwrap().permissions();
    readonly.set_readonly(true);
    std::fs::set_permissions(&db, readonly).unwrap();

    let clock = TestClock::new();
    let mut h = TestServer::connect(fixture, clock.clone(), "test-client").await;
    h.wait_for_startup_rescan().await;
    let out = h.call_ok("list_sources", json!({})).await;

    assert_eq!(out.structured["indexing"], false);
    assert_eq!(out.structured["indexedAt"], serde_json::Value::Null);
    assert_eq!(
        out.structured["sources"][0]["sessions"], 3,
        "the Index as it stands"
    );
    assert!(!out.text.contains(WARNING), "{}", out.text);

    // The next rescan, 30 s on, fails the same way and still fails no call.
    clock.advance(Duration::seconds(31));
    let again = h.call_ok("list_sources", json!({})).await;
    assert_eq!(again.structured["indexing"], false);
    assert_eq!(again.structured["indexedAt"], serde_json::Value::Null);
}

/// Claude Code's adapter, but every `discover` panics.
struct Panics;

impl Adapter for Panics {
    fn info(&self) -> &'static AdapterInfo {
        Slow::inner().info()
    }

    fn discover(&self, _env: &Env) -> Vec<StoreFile> {
        panic!("a broken adapter");
    }

    fn read(&self, file: &StoreFile, env: &Env, out: &mut dyn Sink) {
        Slow::inner().read(file, env, out)
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_rescan_that_panics_fails_no_call_and_leaves_no_rescan_running() {
    static PANICS: [&dyn Adapter; 1] = [&Panics];
    let mut h = connect(&PANICS, TestClock::new()).await;
    h.wait_for_startup_rescan().await;

    let started = Instant::now();
    let out = h.call_ok("list_sources", json!({})).await;

    assert!(started.elapsed() < StdDuration::from_secs(1));
    assert_eq!(out.structured["indexing"], false);
    assert_eq!(out.structured["indexedAt"], serde_json::Value::Null);
}

#[tokio::test]
async fn an_index_whose_rebuild_would_drop_removed_sessions_is_refused_and_left_alone() {
    let fx = Fixture::of(&["cla"]);
    let gone = ".claude/projects/-tmp-gone/22222222-2222-4222-8222-222222222222.jsonl";
    let mut core = aigrep_core::Aigrep::open(fx.env()).unwrap();
    core.rescan(&mut |_| {}).unwrap();
    std::fs::remove_file(fx.home.path().join(gone)).unwrap();
    core.rescan(&mut |_| {}).unwrap();
    drop(core);
    let db = fx.aigrep_home.path().join("index.db");
    let conn = rusqlite::Connection::open(&db).unwrap();
    conn.pragma_update(None, "user_version", 7 << 20).unwrap();
    drop(conn);
    let before = std::fs::read(&db).unwrap();

    let h = TestServer::on(fx).await;
    let refused = h
        .client
        .call_tool(rmcp::model::CallToolRequestParams::new("list_sources"))
        .await
        .unwrap_err()
        .to_string();

    assert!(refused.contains("1 removed session "), "{refused}");
    assert!(refused.contains("run `aigrep"), "{refused}");
    assert!(std::fs::read(&db).unwrap() == before);
}
