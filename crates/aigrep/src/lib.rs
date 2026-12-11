//! The `aigrep` program, shared by the `aigrep` and `aig` binaries.

mod headless;

use std::io::{self, Write};
use std::process::ExitCode;

use aigrep_core::{Aigrep, Env, Query, RescanSummary};
use clap::{Parser, Subcommand};

/// Search, read and resume past AI coding sessions across multiple AI harnesses.
#[derive(Debug, Parser)]
#[command(version, about, args_conflicts_with_subcommands = true)]
pub struct Cli {
    /// Search every session and print the hits as plain text.
    query: Option<String>,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Run one incremental rescan of every store, then exit.
    Index {
        /// Delete the index and rebuild it from scratch.
        #[arg(long)]
        rebuild: bool,
        /// Build the semantic index (coming in v1.1).
        #[arg(long)]
        semantic: bool,
    },
}

/// Entry point for both binaries.
pub fn run() -> ExitCode {
    let cli = Cli::parse();
    let result = match (cli.command, cli.query) {
        (Some(Command::Index { semantic: true, .. }), _) => {
            println!("semantic search is coming in v1.1");
            Ok(())
        }
        (Some(Command::Index { rebuild, .. }), _) => index(rebuild),
        (None, Some(query)) => search(&query),
        (None, None) => Ok(()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("aigrep: {e}");
            ExitCode::FAILURE
        }
    }
}

fn search(query: &str) -> Result<(), Box<dyn std::error::Error>> {
    let mut core = Aigrep::open(Env::from_process())?;
    core.rescan(&mut |_| {})?;
    let results = core.search(&Query::literal(query))?;
    let mut out = io::stdout().lock();
    headless::print_results(&results, &mut out)?;
    out.flush()?;
    Ok(())
}

fn index(rebuild: bool) -> Result<(), Box<dyn std::error::Error>> {
    let mut core = Aigrep::open(Env::from_process())?;
    let (verb, summary) = if rebuild {
        ("rebuilt", core.rebuild(&mut |_| {})?)
    } else {
        ("indexed", core.rescan(&mut |_| {})?)
    };
    println!("{verb} · {}", describe(&summary));
    Ok(())
}

fn describe(s: &RescanSummary) -> String {
    format!(
        "{} files read · {} sessions written · {} removed",
        s.files_read, s.sessions_written, s.sessions_removed
    )
}
