//! The Semantic model download, the one place aigrep uses the network (ADR 0004): only
//! `aigrep index --semantic`, after the user confirms, reaches it.

use std::io::{self, BufRead, Read, Write};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

pub use aigrep_core::semantic::Asset;
use sha2::{Digest, Sha256};
use tempfile::NamedTempFile;

/// Why a download failed. Nothing is kept when it does.
#[derive(Debug)]
pub enum Error {
    /// No connection, an HTTP error status, or the connection broke.
    Http(String),
    /// The bytes aren't the pinned ones.
    Checksum {
        expected: String,
        got: String,
    },
    Io(io::Error),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Http(e) => write!(f, "download failed: {e}"),
            Error::Checksum { expected, got } => write!(
                f,
                "download failed its checksum (sha256 {got}, expected {expected}): nothing kept"
            ),
            Error::Io(e) => write!(f, "download failed: {e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Error::Io(e)
    }
}

/// Downloads `asset` (following redirects, as GitHub's to its asset host) into a temp file in
/// `dir`, checking its size and sha256. Reports (bytes done, bytes total) as it goes. The temp
/// file is deleted when the returned handle drops, and at once on any failure.
pub fn fetch(
    asset: &Asset,
    dir: &Path,
    on_progress: &mut dyn FnMut(u64, u64),
) -> Result<NamedTempFile, Error> {
    let mut file = tempfile::Builder::new()
        .prefix(".download-")
        .tempfile_in(dir)?;
    let mut response = agent()
        .get(&asset.url)
        .call()
        .map_err(|e| Error::Http(e.to_string()))?;
    let mut body = response.body_mut().with_config().limit(asset.size).reader();
    let mut hasher = Sha256::new();
    let mut buf = vec![0; 1 << 16];
    let mut done = 0;
    on_progress(0, asset.size);
    loop {
        let n = body
            .read(&mut buf)
            .map_err(|e| Error::Http(e.to_string()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        file.write_all(&buf[..n])?;
        done += n as u64;
        on_progress(done, asset.size);
    }
    file.flush()?;
    let got: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if got != asset.sha256 {
        return Err(Error::Checksum {
            expected: asset.sha256.clone(),
            got,
        });
    }
    Ok(file)
}

/// An HTTPS client on rustls with webpki's roots. Proxies come from the usual variables.
///
/// rustls deprecated its ring provider for lacking post-quantum key exchange; aws-lc-rs has it
/// but needs a heavier C build on every release target. The download is public and checked
/// against its pinned sha256, so ring's classical key exchange is enough here.
#[allow(deprecated)]
fn agent() -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::Rustls)
        .root_certs(ureq::tls::RootCerts::WebPki)
        .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .max_redirects(10)
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_recv_response(Some(Duration::from_secs(60)))
        .user_agent(concat!("aigrep/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

/// Asks `question` on `output` and reads the answer from `input`: only `y` or `yes` (any case)
/// is a yes.
pub fn ask(question: &str, input: &mut dyn BufRead, output: &mut dyn Write) -> io::Result<bool> {
    write!(output, "{question} [y/N] ")?;
    output.flush()?;
    let mut answer = String::new();
    input.read_line(&mut answer)?;
    Ok(matches!(
        answer.trim().to_ascii_lowercase().as_str(),
        "y" | "yes"
    ))
}

/// A size as the prompt states it, in decimal units: `46 MB`, `1.5 MB`, `61 KB`.
pub fn size(bytes: u64) -> String {
    const KB: f64 = 1e3;
    const MB: f64 = 1e6;
    let b = bytes as f64;
    if b >= 10.0 * MB {
        format!("{:.0} MB", b / MB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else {
        format!("{:.0} KB", (b / KB).max(1.0))
    }
}

/// The download's progress line on stderr: redrawn in place on a terminal, else one line
/// once it's done.
pub(crate) struct Progress {
    model: String,
    terminal: bool,
    start: std::time::Instant,
    shown: Option<std::time::Instant>,
    last: (u64, u64),
}

impl Progress {
    pub(crate) fn new(model: &str) -> Self {
        use std::io::IsTerminal;
        Progress {
            model: model.to_owned(),
            terminal: io::stderr().is_terminal(),
            start: std::time::Instant::now(),
            shown: None,
            last: (0, 0),
        }
    }

    pub(crate) fn update(&mut self, done: u64, total: u64) {
        self.last = (done, total);
        if !self.terminal
            || self
                .shown
                .is_some_and(|at| at.elapsed() < Duration::from_millis(100))
        {
            return;
        }
        self.shown = Some(std::time::Instant::now());
        let mut err = io::stderr().lock();
        let _ = write!(
            err,
            "\r\x1b[2Kdownloading {} · {} of {}",
            self.model,
            size(done),
            size(total)
        );
        let _ = err.flush();
    }

    pub(crate) fn finish(&mut self) {
        let (done, total) = self.last;
        let mut err = io::stderr().lock();
        if self.terminal {
            let _ = write!(err, "\r\x1b[2K");
        }
        if total > 0 && done == total {
            let _ = writeln!(
                err,
                "downloaded {} · {} in {}s",
                self.model,
                size(done),
                self.start.elapsed().as_secs()
            );
        }
    }
}
