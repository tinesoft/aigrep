//! The `aigrep` program, shared by the `aigrep` and `aig` binaries.

mod headless;

use std::io::{self, Write};
use std::process::ExitCode;

use aigrep_core::{Aigrep, Env, Query};
use clap::Parser;

/// Search, read and resume past AI coding sessions across multiple AI harnesses.
#[derive(Debug, Parser)]
#[command(version, about)]
pub struct Cli {
    /// Search every session and print the hits as plain text.
    query: Option<String>,
}

/// Entry point for both binaries.
pub fn run() -> ExitCode {
    let cli = Cli::parse();
    let Some(query) = cli.query else {
        return ExitCode::SUCCESS;
    };
    match search(&query) {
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
