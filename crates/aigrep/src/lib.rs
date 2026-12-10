//! The `aigrep` program, shared by the `aigrep` and `aig` binaries.

use std::process::ExitCode;

use clap::Parser;

/// Search, read and resume past AI coding sessions across multiple AI harnesses.
#[derive(Debug, Parser)]
#[command(version, about)]
pub struct Cli {}

/// Entry point for both binaries.
pub fn run() -> ExitCode {
    let _cli = Cli::parse();
    ExitCode::SUCCESS
}
