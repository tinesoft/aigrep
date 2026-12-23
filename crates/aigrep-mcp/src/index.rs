//! The server's hold on the Index: one writer that rescans, one reader that tool calls go
//! through, and the envelope every result carries. tokio stays out of the core: every core call
//! runs on `spawn_blocking`.
//!
//! Refresh rules: a call rescans only if the last rescan finished [`FRESH`] ago or more (or
//! joins the one running), waits for it at most [`WAIT`], then answers from the Index as it
//! stands. No file watcher runs. Each refresh also checks whether the Semantic model is
//! installed (see [`Index::semantic`]).
//!
//! An Index whose rebuild would drop removed Sessions is refused (ADR 0007): every call tries to
//! open it again, and rescans as soon as the user has settled it.

use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use aigrep_core::adapters::Adapter;
use aigrep_core::{semantic, Aigrep, Env, Error};
use chrono::{DateTime, SecondsFormat, Utc};
use rmcp::ErrorData;
use schemars::JsonSchema;
use serde::Serialize;
use tokio::sync::watch;
use tokio::task::JoinHandle;

use crate::failure::Failure;
use crate::Clock;

/// A rescan that finished less than this ago is fresh enough: calls don't start another.
const FRESH: chrono::TimeDelta = chrono::TimeDelta::seconds(30);

/// How long a call waits for a running rescan before it answers anyway.
const WAIT: Duration = Duration::from_secs(2);

/// The line a result's text starts with while a rescan is still running.
pub(crate) const INDEXING_WARNING: &str = "⚠ aigrep is still indexing; results may be incomplete.";

/// `{ indexedAt, indexing }`, on every result (`#[serde(flatten)]` it into the output).
#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Envelope {
    /// When the server's last rescan finished (RFC 3339), or null if none has.
    pub indexed_at: Option<String>,
    /// Whether a rescan is running, so results may be incomplete.
    pub indexing: bool,
}

/// What a tool reads through: the Index, the environment and the clock.
pub(crate) struct Index {
    env: Env,
    adapters: &'static [&'static dyn Adapter],
    clock: Arc<dyn Clock>,
    opened: Mutex<Option<Arc<Opened>>>,
    status: Mutex<Status>,
    /// Whether a rescan is running; calls wait on it turning false.
    running: watch::Sender<bool>,
    /// Whether the Semantic model is installed, as last checked: at startup and on refresh.
    semantic: AtomicBool,
}

/// The two facades on the Index, opened on first use.
struct Opened {
    writer: Mutex<Aigrep>,
    reader: Mutex<Aigrep>,
}

#[derive(Default)]
struct Status {
    /// When the last successful rescan finished.
    indexed_at: Option<DateTime<Utc>>,
    /// When the last rescan finished, failed or not.
    finished_at: Option<DateTime<Utc>>,
    /// Whether that rescan couldn't open the Index: its rebuild would drop removed Sessions.
    refused: bool,
}

impl Index {
    pub fn new(env: Env, adapters: &'static [&'static dyn Adapter], clock: Arc<dyn Clock>) -> Self {
        let index = Index {
            env,
            adapters,
            clock,
            opened: Mutex::new(None),
            status: Mutex::new(Status::default()),
            running: watch::Sender::new(false),
            semantic: AtomicBool::new(false),
        };
        index.check_semantic();
        index
    }

    /// Whether the Semantic model was installed when last checked (at startup and on every
    /// refresh): what the `search_sessions` description and the recall prompt offer.
    pub fn semantic(&self) -> bool {
        self.semantic.load(Ordering::Relaxed)
    }

    /// Checks whether the Semantic model is installed: a folder listing and one small file,
    /// never the model itself. A model that can't be read counts as absent.
    fn check_semantic(&self) {
        let installed = matches!(semantic::installed(&self.env), Ok(Some(_)));
        self.semantic.store(installed, Ordering::Relaxed);
    }

    /// Starts one incremental rescan in the background, unless one is running. A failure goes
    /// to stderr only.
    pub fn start_rescan(self: &Arc<Self>) -> JoinHandle<()> {
        let started = self
            .running
            .send_if_modified(|running| !std::mem::replace(running, true));
        if !started {
            return tokio::spawn(async {});
        }
        let index = Arc::clone(self);
        tokio::task::spawn_blocking(move || {
            let outcome = panic::catch_unwind(AssertUnwindSafe(|| {
                index.opened().and_then(|o| {
                    let mut writer = o.writer.lock().unwrap_or_else(PoisonError::into_inner);
                    writer.rescan(&mut |_| {})
                })
            }));
            {
                let mut status = index.status.lock().unwrap();
                let now = index.clock.now();
                status.finished_at = Some(now);
                status.refused = matches!(outcome, Ok(Err(Error::WouldDropRemoved(_))));
                let failure = match outcome {
                    Ok(Ok(_)) => None,
                    Ok(Err(e)) => Some(e.to_string()),
                    Err(_) => Some("it panicked".to_string()),
                };
                match failure {
                    None => status.indexed_at = Some(now),
                    Some(why) => eprintln!("aigrep-mcp: rescan failed: {why}"),
                }
            }
            index.running.send_replace(false);
        })
    }

    /// The refresh rules: start a rescan unless the last one is fresh (or join the one
    /// running), then wait for it at most [`WAIT`]. Fails while the Index is refused.
    async fn refresh(self: &Arc<Self>) -> Result<(), Failure> {
        self.check_semantic();
        if self.status.lock().unwrap().refused {
            let index = Arc::clone(self);
            blocking(move || index.opened()).await??;
            // Settled since: the last rescan read nothing, so it doesn't count.
            let mut status = self.status.lock().unwrap();
            if std::mem::take(&mut status.refused) {
                status.finished_at = None;
            }
        }
        let finished_at = self.status.lock().unwrap().finished_at;
        if finished_at.is_none_or(|t| self.clock.now() - t >= FRESH) {
            drop(self.start_rescan());
        }
        let mut running = self.running.subscribe();
        let _ = tokio::time::timeout(WAIT, running.wait_for(|running| !*running)).await;
        Ok(())
    }

    /// Refreshes the Index by the refresh rules, then runs `read` on the reader with the
    /// clock's "now", off the async runtime, and returns its answer with the envelope as it
    /// stands afterwards.
    pub async fn read<T: Send + 'static>(
        self: &Arc<Self>,
        read: impl FnOnce(&Aigrep, DateTime<Utc>) -> aigrep_core::Result<T> + Send + 'static,
    ) -> Result<(Envelope, T), Failure> {
        self.refresh().await?;
        let index = Arc::clone(self);
        let answer = blocking(move || {
            let opened = index.opened()?;
            let reader = opened.reader.lock().unwrap();
            read(&reader, index.clock.now())
        })
        .await??;
        Ok((self.envelope(), answer))
    }

    /// Refreshes the Index by the refresh rules, then gives every user and agent Message
    /// without a vector one from the Semantic model, as a headless semantic search does first.
    /// `false` when no Semantic model is installed: nothing is downloaded.
    pub async fn embed_missing(self: &Arc<Self>) -> Result<bool, Failure> {
        self.refresh().await?;
        let index = Arc::clone(self);
        let embedded = blocking(move || {
            let opened = index.opened()?;
            let mut writer = opened.writer.lock().unwrap_or_else(PoisonError::into_inner);
            writer.embed_missing(&mut |_, _| {})
        })
        .await?;
        match embedded {
            Ok(_) => Ok(true),
            Err(Error::SemanticOff) => {
                self.semantic.store(false, Ordering::Relaxed);
                Ok(false)
            }
            Err(e) => Err(e.into()),
        }
    }

    /// The clock's "now".
    pub fn now(&self) -> DateTime<Utc> {
        self.clock.now()
    }

    /// The environment the Index was opened with (home, current directory, variables).
    pub fn env(&self) -> &Env {
        &self.env
    }

    pub fn envelope(&self) -> Envelope {
        let indexed_at = self.status.lock().unwrap().indexed_at;
        Envelope {
            indexed_at: indexed_at.map(rfc3339),
            indexing: *self.running.borrow(),
        }
    }

    fn opened(&self) -> aigrep_core::Result<Arc<Opened>> {
        let mut slot = self.opened.lock().unwrap();
        if let Some(opened) = &*slot {
            return Ok(Arc::clone(opened));
        }
        let writer = Aigrep::open_with_adapters(self.env.clone(), self.adapters)?;
        let reader = writer.reader()?;
        let opened = Arc::new(Opened {
            writer: Mutex::new(writer),
            reader: Mutex::new(reader),
        });
        *slot = Some(Arc::clone(&opened));
        Ok(opened)
    }
}

/// Runs `core_call` off the async runtime.
async fn blocking<T: Send + 'static>(
    core_call: impl FnOnce() -> T + Send + 'static,
) -> Result<T, ErrorData> {
    tokio::task::spawn_blocking(core_call)
        .await
        .map_err(|e| ErrorData::internal_error(e.to_string(), None))
}

/// A time as `aigrep sources --json` prints it.
pub(crate) fn rfc3339(t: DateTime<Utc>) -> String {
    t.to_rfc3339_opts(SecondsFormat::AutoSi, true)
}
