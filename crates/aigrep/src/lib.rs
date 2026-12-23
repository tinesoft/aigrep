//! The `aigrep` program, run by the `aigrep` binary.

pub mod app;
/// The one `config.toml`, owned by the core.
pub use aigrep_core::config;
pub mod download;
mod effects;
mod headless;
pub mod progress;
mod rebuild;
pub mod theme;
mod tui;
pub mod ui;

use std::io::{self, IsTerminal, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use aigrep_core::hook::{self, Shell};
use aigrep_core::semantic;
use aigrep_core::{tokenize, Aigrep, Env, Error, MatchMode, Query, RescanSummary, TokenKind};
use clap::{ArgGroup, Parser, Subcommand, ValueEnum};
use rebuild::Consent;

/// Search, read and resume past AI coding sessions across multiple AI harnesses.
#[derive(Debug, Parser)]
#[command(version, about, args_conflicts_with_subcommands = true)]
#[command(group = ArgGroup::new("headless").args(["query", "file"]))]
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

    /// Rebuild the index without asking when a new format needs it, even if that drops removed
    /// sessions (ones their harness no longer keeps). Without a terminal and without `--yes`,
    /// aigrep refuses.
    #[arg(long, requires = "headless")]
    yes: bool,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Run one incremental rescan of every store, then exit.
    Index {
        /// Delete the index and rebuild it from scratch. If that drops removed sessions (ones
        /// their harness no longer keeps), it first asks, and offers to export them.
        #[arg(long)]
        rebuild: bool,
        /// Turn semantic search on: download the Semantic model once you confirm (the only
        /// time aigrep uses the network), then give every user and agent message a vector.
        #[arg(long)]
        semantic: bool,
        /// The Semantic model: `english` (the default), `multilingual` (about 100 languages),
        /// or a model file you fetched yourself (a tar, or a folder), used without the network.
        #[arg(long, value_name = "english|multilingual|PATH", requires = "semantic")]
        semantic_model: Option<String>,
        /// Drop every removed session (one its harness no longer keeps) from the index, once
        /// you confirm.
        #[arg(long, conflicts_with_all = ["rebuild", "semantic", "no_semantic"])]
        prune: bool,
        /// Answer yes, for scripts, to dropping removed sessions (`--prune`, or any rebuild of the
        /// index, which a new format can need too). With `--semantic` it only agrees to the
        /// download: add `--rebuild` to agree to the rebuild as well. Without a terminal and
        /// without `--yes`, it refuses.
        #[arg(long)]
        yes: bool,
        /// Turn semantic search off: delete the Semantic model and every vector.
        #[arg(long, conflicts_with = "semantic")]
        no_semantic: bool,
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
        /// Rebuild the index without asking when a new format needs it, even if that drops
        /// removed sessions. Without a terminal and without `--yes`, it refuses.
        #[arg(long)]
        yes: bool,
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
                no_semantic: true,
                yes,
                ..
            } => index_no_semantic(*yes),
            Command::Index {
                rebuild,
                semantic: true,
                semantic_model,
                yes,
                ..
            } => index_semantic(*rebuild, semantic_model.as_deref(), *yes),
            Command::Index {
                prune: true, yes, ..
            } => index_prune(*yes),
            Command::Index { rebuild, yes, .. } => index(*rebuild, *yes),
            Command::Init { shell } => init(shell),
            Command::Sources { json, yes } => sources(*json, *yes),
        }
    } else if let Some(path) = &cli.file {
        files(path, cli.json, cli.yes)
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

fn open(yes: bool) -> Result<Aigrep, Failure> {
    let mut core = rebuild::open(Consent::from_yes(yes))?;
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
    let mut core = open(cli.yes)?;
    if mode == MatchMode::Semantic {
        announce_newer_model(&core)?;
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

fn files(path: &std::path::Path, json: bool, yes: bool) -> Result<(), Failure> {
    let sessions = open(yes)?.sessions_touching(path)?;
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

fn sources(json: bool, yes: bool) -> Result<(), Failure> {
    let core = open(yes)?;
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

fn index(rebuild: bool, yes: bool) -> Result<(), Failure> {
    let mut core = rebuild::open(Consent::from_yes(yes))?;
    let line = if rebuild {
        rebuilt(&rebuild::rebuild(&mut core, None, Consent::from_yes(yes))?)
    } else {
        update_index(&mut core)?
    };
    announce_newer_model(&core)?;
    // A rebuild starts the index over, vectors included: they're recomputed with the model
    // already installed, never downloaded again.
    match core.semantic_status()? {
        Some(status) if rebuild => embed_and_report(&mut core, &line, &status.model)?,
        _ => println!("{line}"),
    }
    Ok(())
}

/// `index --prune`: brings the index up to date, then drops its removed sessions once the user
/// confirms. Without a terminal to ask on, it refuses unless `yes`.
fn index_prune(yes: bool) -> Result<(), Failure> {
    if !yes && !io::stdin().is_terminal() {
        return Err(Failure::InvalidQuery(
            "not dropping removed sessions without your consent: run it in a terminal, or add --yes"
                .into(),
        ));
    }
    let mut core = rebuild::open(Consent::from_yes(yes))?;
    println!("{}", update_index(&mut core)?);
    let removed = core.removed_count()?;
    if removed > 0 && !yes {
        let mut err = io::stderr().lock();
        let why = match removed {
            1 => "its harness no longer keeps it: once dropped, aigrep can't index it again",
            _ => "their harness no longer keeps them: once dropped, aigrep can't index them again",
        };
        writeln!(err, "{why}")?;
        let sessions = headless::count(removed, "removed session");
        let question = format!("Drop {sessions} from the index?");
        if !download::ask(&question, &mut io::stdin().lock(), &mut err)? {
            return Err(Failure::Other("nothing dropped".into()));
        }
    }
    let dropped = headless::count(core.prune_removed()?, "removed session");
    println!("pruned · {dropped} dropped from the index");
    Ok(())
}

/// Brings the index up to date: the start of the summary line (`indexed · 3 files read · …`).
fn update_index(core: &mut Aigrep) -> Result<String, Failure> {
    let summary = core.rescan(&mut |_| {})?;
    Ok(format!("indexed · {}", describe(&summary)))
}

/// The start of the summary line after a rebuild.
fn rebuilt(summary: &RescanSummary) -> String {
    format!("rebuilt · {}", describe(summary))
}

/// Embeds every message without a vector, then prints the summary line `line` began, with the
/// Semantic model `model`.
fn embed_and_report(core: &mut Aigrep, line: &str, model: &str) -> Result<(), Failure> {
    let embedded = progress::embed_missing(core)?;
    println!("{line} · semantic model {model} · {embedded} messages embedded");
    Ok(())
}

/// Says on stderr when this aigrep pins a newer version of the installed Semantic model: it
/// is only downloaded by `aigrep index --semantic`, after the user confirms again.
fn announce_newer_model(core: &Aigrep) -> Result<(), Failure> {
    let Some(installed) = semantic::installed(core.env())? else {
        return Ok(());
    };
    let pinned = semantic::Pinned::for_env(core.env())?;
    if let Some(model) = pinned.model(&installed.id) {
        if !model.is_installed_as(&installed) {
            eprintln!(
                "{} · aigrep index --semantic downloads it",
                newer_model(model)
            );
        }
    }
    Ok(())
}

fn newer_model(model: &semantic::PinnedModel) -> String {
    format!(
        "a newer {} Semantic model is available: {}, {} from {}",
        model.id,
        model.source.repo,
        download::size(model.asset.size),
        model.asset.host()
    )
}

/// The Semantic model `index --semantic` turns on.
enum Choice {
    /// A pinned model, downloaded unless installed as pinned.
    Pinned(semantic::PinnedModel),
    /// A model file the user fetched: no network.
    Local(PathBuf),
    /// The local model installed before, kept.
    Installed,
}

/// `--semantic-model` names a pinned model or a local file; without it, the model installed
/// stays (or its newer version is offered), else the default model.
fn choose(
    named: Option<&str>,
    pinned: &semantic::Pinned,
    installed: Option<&semantic::Manifest>,
) -> Choice {
    match named {
        Some(name) => match pinned.model(name) {
            Some(model) => Choice::Pinned(model.clone()),
            None => Choice::Local(env().cwd().join(name)),
        },
        None => match installed {
            Some(m) => match pinned.model(&m.id) {
                Some(model) => Choice::Pinned(model.clone()),
                None => Choice::Installed,
            },
            None => Choice::Pinned(pinned.default_model().clone()),
        },
    }
}

/// `index --semantic`: installs the Semantic model (downloading it once the user confirms),
/// brings the index up to date and embeds it.
fn index_semantic(rebuild: bool, named: Option<&str>, yes: bool) -> Result<(), Failure> {
    let consent = Consent::for_semantic(rebuild, yes);
    let mut core = rebuild::open(consent)?;
    let agreed = if rebuild {
        // Before anything is downloaded or installed.
        rebuild::confirm(&core, consent)?
    } else {
        None
    };
    let installed = semantic::installed(core.env())?;
    let pinned = semantic::Pinned::for_env(core.env())?;
    let id = match choose(named, &pinned, installed.as_ref()) {
        Choice::Local(path) if !path.exists() => {
            let names: Vec<&str> = pinned.models.iter().map(|m| m.id.as_str()).collect();
            return Err(Failure::InvalidQuery(format!(
                "no Semantic model `{}`: {}, or a model file",
                named.unwrap_or_default(),
                names.join(", ")
            )));
        }
        Choice::Local(path) => core.install_semantic_model(&path)?.id,
        Choice::Installed => installed.map(|m| m.id).unwrap_or_default(),
        Choice::Pinned(model) if installed.as_ref().is_some_and(|m| model.is_installed_as(m)) => {
            model.id
        }
        Choice::Pinned(model) => {
            let newer = installed.as_ref().is_some_and(|m| m.id == model.id);
            agree_to_download(&model, &pinned, newer, yes)?;
            let dir = core.env().semantic_dir();
            std::fs::create_dir_all(&dir)?;
            let mut line = download::Progress::new(&model.id);
            let file = download::fetch(&model.asset, &dir, &mut |done, total| {
                line.update(done, total)
            });
            line.finish();
            let file = file?;
            core.install_semantic_model_as(file.path(), &model.id)?.id
        }
    };
    let line = if rebuild {
        rebuilt(&rebuild::rebuild(&mut core, agreed, consent)?)
    } else {
        update_index(&mut core)?
    };
    embed_and_report(&mut core, &line, &id)
}

/// States the download (model, size, host) on stderr and asks for it. `--yes` skips the
/// question; without a terminal to ask on, nothing is downloaded.
fn agree_to_download(
    model: &semantic::PinnedModel,
    pinned: &semantic::Pinned,
    newer: bool,
    yes: bool,
) -> Result<(), Failure> {
    let size = download::size(model.asset.size);
    let host = model.asset.host();
    let mut err = io::stderr().lock();
    if newer {
        writeln!(err, "{}", newer_model(model))?;
        writeln!(
            err,
            "  its vectors are recomputed: the old ones can't be compared with the new"
        )?;
    } else {
        writeln!(
            err,
            "semantic search needs the {} Semantic model: {}, {size} from {host}",
            model.id, model.source.repo
        )?;
        for other in pinned.models.iter().filter(|m| m.id != model.id) {
            writeln!(
                err,
                "  or --semantic-model {}: {}, {}",
                other.id,
                other.source.repo,
                download::size(other.asset.size)
            )?;
        }
    }
    writeln!(
        err,
        "  kept in {}, downloaded once",
        env().semantic_dir().display()
    )?;
    if yes {
        return Ok(());
    }
    if !io::stdin().is_terminal() {
        return Err(Failure::InvalidQuery(format!(
            "not downloading {size} without your consent: run it in a terminal, or add --yes"
        )));
    }
    let question = format!("Download {size} from {host}?");
    if download::ask(&question, &mut io::stdin().lock(), &mut err)? {
        Ok(())
    } else {
        Err(Failure::Other("nothing downloaded".into()))
    }
}

/// `index --no-semantic`: deletes the Semantic model and every vector.
fn index_no_semantic(yes: bool) -> Result<(), Failure> {
    let mut core = rebuild::open(Consent::from_yes(yes))?;
    match core.remove_semantic_model()? {
        Some(status) => println!(
            "semantic search off · deleted the {} Semantic model and its vectors ({})",
            status.model,
            download::size(status.bytes)
        ),
        None => println!("semantic search is already off"),
    }
    Ok(())
}

fn describe(s: &RescanSummary) -> String {
    format!(
        "{} files read · {} sessions written · {} removed kept · {} deleted",
        s.files_read, s.sessions_written, s.sessions_kept, s.sessions_deleted
    )
}
