//! The `aigrep` program, run by the `aigrep` binary.

pub mod app;
/// The one `config.toml`, owned by the core.
pub use aigrep_core::config;
mod effects;
mod headless;
pub mod progress;
pub mod theme;
mod tui;
pub mod ui;

use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use aigrep_core::hook::{self, Shell};
use aigrep_core::{tokenize, Aigrep, Env, Error, MatchMode, Query, RescanSummary, TokenKind};
use clap::{Parser, Subcommand, ValueEnum};

/// Search, read and resume past AI coding sessions across multiple AI harnesses.
#[derive(Debug, Parser)]
#[command(version, about, args_conflicts_with_subcommands = true)]
pub struct Cli {
    #[command(subcommand)]
    command: Option<Command>,

    /// Search every session and print the hits as plain text. Facets (`role:user`, `-harness:cla`,
    /// `after:7d`, …) work as in the TUI; any invalid token exits 2.
    query: Option<String>,

    /// Only these harnesses (codes, comma-separated): adds `harness:<codes>`.
    #[arg(long, value_name = "CODES")]
    harness: Option<String>,

    /// Only these roles (comma-separated): adds `role:<roles>`.
    #[arg(long, value_name = "ROLES")]
    role: Option<String>,

    /// Only sessions updated after a duration ago (`7d`, `12h`) or a date (`2026-11-01`).
    #[arg(long, value_name = "WHEN")]
    after: Option<String>,

    /// Only sessions whose project path contains this text.
    #[arg(long, value_name = "TEXT")]
    project: Option<String>,

    /// Print at most this many sessions.
    #[arg(long, value_name = "N")]
    limit: Option<usize>,

    /// How the free text matches.
    #[arg(long, value_enum, default_value_t = Mode::Literal)]
    mode: Mode,

    /// Print one JSON line per hit (per session with `--file`). Ranges are byte offsets in `text`.
    #[arg(long)]
    json: bool,

    /// List the sessions that touched a file (a path, or its trailing components).
    #[arg(long, value_name = "PATH", conflicts_with = "query")]
    file: Option<PathBuf>,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Run one incremental rescan of every store, then exit.
    Index {
        /// Delete the index and rebuild it from scratch.
        #[arg(long)]
        rebuild: bool,
        /// Turn semantic search on: install the Semantic model and give every user and agent
        /// message a vector.
        #[arg(long)]
        semantic: bool,
        /// The Semantic model: a local model file (a tar, or a folder) for now.
        #[arg(long, value_name = "PATH", requires = "semantic")]
        semantic_model: Option<String>,
    },
    /// Print the shell hook that lets `enter` cd into a project when aigrep exits.
    /// Add `eval "$(aigrep init zsh)"` (bash alike), `aigrep init fish | source` or
    /// `Invoke-Expression (& aigrep init pwsh | Out-String)` to your shell's rc file.
    Init {
        /// zsh, bash, fish or pwsh.
        shell: String,
    },
    /// List every harness: support, store, sessions, size, last indexed time and status.
    Sources {
        /// Print one JSON line per harness.
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum Mode {
    Literal,
    Regex,
    Fuzzy,
    Semantic,
}

impl From<Mode> for MatchMode {
    fn from(mode: Mode) -> Self {
        match mode {
            Mode::Literal => MatchMode::Literal,
            Mode::Regex => MatchMode::Regex,
            Mode::Fuzzy => MatchMode::Fuzzy,
            Mode::Semantic => MatchMode::Semantic,
        }
    }
}

/// Exit code for a query the CLI refuses to run.
const INVALID_QUERY: u8 = 2;

/// Entry point for both binaries.
pub fn run() -> ExitCode {
    let cli = Cli::parse();
    let outcome = if let Some(command) = &cli.command {
        match command {
            Command::Index {
                semantic: true,
                semantic_model,
                ..
            } => index_semantic(semantic_model.as_deref()),
            Command::Index { rebuild, .. } => index(*rebuild),
            Command::Init { shell } => init(shell),
            Command::Sources { json } => sources(*json),
        }
    } else if let Some(path) = &cli.file {
        files(path, cli.json)
    } else if let Some(text) = cli.query_text() {
        search(&cli, &text)
    } else {
        tui::run()
    };
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(Failure::InvalidQuery(message)) => {
            eprintln!("aigrep: {message}");
            ExitCode::from(INVALID_QUERY)
        }
        Err(Failure::Other(e)) => {
            eprintln!("aigrep: {e}");
            ExitCode::FAILURE
        }
    }
}

enum Failure {
    InvalidQuery(String),
    Other(Box<dyn std::error::Error>),
}

impl<E: Into<Box<dyn std::error::Error>>> From<E> for Failure {
    fn from(e: E) -> Self {
        Failure::Other(e.into())
    }
}

impl Cli {
    /// The query with the facet flags appended as facet tokens.
    fn query_text(&self) -> Option<String> {
        let mut text = self.query.clone()?;
        for (key, value) in [
            ("harness", &self.harness),
            ("role", &self.role),
            ("after", &self.after),
            ("project", &self.project),
        ] {
            if let Some(value) = value {
                if value.contains(char::is_whitespace) {
                    text += &format!(" {key}:\"{value}\"");
                } else {
                    text += &format!(" {key}:{value}");
                }
            }
        }
        Some(text)
    }
}

/// This process's environment, with the index where `[index] location` puts it.
fn env() -> Env {
    Env::from_process().configured()
}

fn open() -> Result<Aigrep, Failure> {
    let mut core = Aigrep::open(env())?;
    core.rescan(&mut |_| {})?;
    Ok(core)
}

fn search(cli: &Cli, text: &str) -> Result<(), Failure> {
    let mode = MatchMode::from(cli.mode);
    for token in tokenize(text, mode) {
        if let TokenKind::Invalid { reason } = token.kind {
            return Err(Failure::InvalidQuery(format!(
                "invalid query token `{}`: {reason}",
                &text[token.span]
            )));
        }
    }
    let mut core = open()?;
    if mode == MatchMode::Semantic {
        // Complete results: every message gets its vector first.
        match progress::embed_missing(&mut core) {
            Err(e @ Error::SemanticOff) => return Err(Failure::InvalidQuery(e.to_string())),
            other => other?,
        };
    }
    let settings = config::Config::read(core.env());
    // Scripts get every hit; only the TUI needs the as-you-type cap.
    let query = Query::new(text, mode)
        .with_settings(&settings)
        .with_limit(cli.limit)
        .with_max_hits(None);
    let results = match core.search(&query) {
        Err(Error::InvalidRegex(e)) => {
            return Err(Failure::InvalidQuery(format!("invalid regex: {e}")))
        }
        other => other?,
    };
    let mut out = io::stdout().lock();
    if cli.json {
        headless::print_json(&results, mode == MatchMode::Semantic, &mut out)?;
    } else {
        headless::print_results(&results, &mut out)?;
    }
    out.flush()?;
    Ok(())
}

fn files(path: &std::path::Path, json: bool) -> Result<(), Failure> {
    let sessions = open()?.sessions_touching(path)?;
    let mut out = io::stdout().lock();
    if json {
        headless::print_sessions_json(&sessions, &mut out)?;
    } else {
        headless::print_sessions(&sessions, &mut out)?;
    }
    out.flush()?;
    Ok(())
}

fn init(shell: &str) -> Result<(), Failure> {
    let shell = Shell::from_name(shell).ok_or(hook::UNSUPPORTED)?;
    print!("{}", shell.wrapper());
    Ok(())
}

fn sources(json: bool) -> Result<(), Failure> {
    let core = open()?;
    let sources = core.sources()?;
    let mut out = io::stdout().lock();
    if json {
        headless::print_sources_json(&sources, core.semantic_status()?.as_ref(), &mut out)?;
    } else {
        headless::print_sources(&sources, chrono::Utc::now(), &mut out)?;
    }
    out.flush()?;
    Ok(())
}

fn index(rebuild: bool) -> Result<(), Failure> {
    let mut core = Aigrep::open(env())?;
    let (verb, summary) = if rebuild {
        ("rebuilt", core.rebuild(&mut |_| {})?)
    } else {
        ("indexed", core.rescan(&mut |_| {})?)
    };
    println!("{verb} · {}", describe(&summary));
    Ok(())
}

/// Until the download (ticket 05), what `index --semantic` says without a model file.
const LOCAL_ONLY: &str = "only a local model file is supported yet: \
    aigrep index --semantic --semantic-model <path>";

/// `index --semantic`: installs the model file, brings the index up to date and embeds it.
fn index_semantic(model: Option<&str>) -> Result<(), Failure> {
    let path = match model {
        None | Some("english" | "multilingual") => {
            return Err(Failure::InvalidQuery(LOCAL_ONLY.into()))
        }
        Some(path) => env().cwd().join(path),
    };
    let mut core = Aigrep::open(env())?;
    let manifest = core.install_semantic_model(&path)?;
    let summary = core.rescan(&mut |_| {})?;
    let embedded = progress::embed_missing(&mut core)?;
    println!(
        "indexed · {} · semantic model {} · {embedded} messages embedded",
        describe(&summary),
        manifest.id
    );
    Ok(())
}

fn describe(s: &RescanSummary) -> String {
    format!(
        "{} files read · {} sessions written · {} removed",
        s.files_read, s.sessions_written, s.sessions_removed
    )
}
