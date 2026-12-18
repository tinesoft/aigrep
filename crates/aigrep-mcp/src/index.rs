//! The server's hold on the Index: one writer that rescans, one reader that tool calls go
//! through, and the envelope every result carries. tokio stays out of the core: every core call
//! runs on `spawn_blocking`.

use std::sync::{Arc, Mutex};

use aigrep_core::adapters::Adapter;
use aigrep_core::{Aigrep, Env};
use chrono::{DateTime, SecondsFormat, Utc};
use rmcp::ErrorData;
use schemars::JsonSchema;
use serde::Serialize;
use tokio::task::JoinHandle;

use crate::Clock;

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
}

/// The two facades on the Index, opened on first use.
struct Opened {
    writer: Mutex<Aigrep>,
    reader: Mutex<Aigrep>,
}

#[derive(Default)]
struct Status {
    indexed_at: Option<DateTime<Utc>>,
    running: bool,
}

impl Index {
    pub fn new(env: Env, adapters: &'static [&'static dyn Adapter], clock: Arc<dyn Clock>) -> Self {
        Index {
            env,
            adapters,
            clock,
            opened: Mutex::new(None),
            status: Mutex::new(Status::default()),
        }
    }

    /// Starts one incremental rescan in the background, unless one is running. A failure goes
    /// to stderr only.
    pub fn start_rescan(self: &Arc<Self>) -> JoinHandle<()> {
        {
            let mut status = self.status.lock().unwrap();
            if status.running {
                return tokio::spawn(async {});
            }
            status.running = true;
        }
        let index = Arc::clone(self);
        tokio::task::spawn_blocking(move || {
            let outcome = index
                .opened()
                .and_then(|o| o.writer.lock().unwrap().rescan(&mut |_| {}));
            let mut status = index.status.lock().unwrap();
            status.running = false;
            match outcome {
                Ok(_) => status.indexed_at = Some(index.clock.now()),
                Err(e) => eprintln!("aigrep-mcp: rescan failed: {e}"),
            }
        })
    }

    /// Runs `read` on the reader with the clock's "now", off the async runtime, and returns
    /// its answer with the envelope as it stands afterwards.
    pub async fn read<T: Send + 'static>(
        self: &Arc<Self>,
        read: impl FnOnce(&Aigrep, DateTime<Utc>) -> aigrep_core::Result<T> + Send + 'static,
    ) -> Result<(Envelope, T), ErrorData> {
        let index = Arc::clone(self);
        let answer = tokio::task::spawn_blocking(move || {
            let opened = index.opened()?;
            let reader = opened.reader.lock().unwrap();
            read(&reader, index.clock.now())
        })
        .await
        .map_err(|e| ErrorData::internal_error(e.to_string(), None))?
        .map_err(|e| ErrorData::internal_error(format!("aigrep: {e}"), None))?;
        Ok((self.envelope(), answer))
    }

    pub fn envelope(&self) -> Envelope {
        let status = self.status.lock().unwrap();
        Envelope {
            indexed_at: status.indexed_at.map(rfc3339),
            indexing: status.running,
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

/// A time as `aigrep sources --json` prints it.
pub(crate) fn rfc3339(t: DateTime<Utc>) -> String {
    t.to_rfc3339_opts(SecondsFormat::AutoSi, true)
}
