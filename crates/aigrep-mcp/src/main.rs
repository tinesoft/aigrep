//! `aigrep-mcp`: serves MCP over stdio. stdout carries only protocol frames; everything else
//! goes to stderr.

use std::process::ExitCode;

use aigrep_core::Env;
use aigrep_mcp::{Server, SystemClock};
use rmcp::{transport::stdio, ServiceExt};

const HELP: &str = "\
aigrep-mcp: an MCP server that lets AI coding tools search and read past AI coding sessions.

An MCP host launches it and speaks MCP over stdin and stdout. It is read-only: it never
writes to a store and never resumes a session.

Usage: aigrep-mcp [--help | --version]

Options:
  -h, --help     Print this help
  -V, --version  Print the version
";

/// Exit code for a command line the binary refuses.
const USAGE: u8 = 2;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => serve(),
        ["-h" | "--help"] => {
            print!("{HELP}");
            ExitCode::SUCCESS
        }
        ["-V" | "--version"] => {
            println!("aigrep-mcp {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!(
                "aigrep-mcp: unexpected argument `{}`; try --help",
                args.join(" ")
            );
            ExitCode::from(USAGE)
        }
    }
}

fn serve() -> ExitCode {
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(e) => {
            eprintln!("aigrep-mcp: {e}");
            return ExitCode::FAILURE;
        }
    };
    let outcome: Result<(), Box<dyn std::error::Error>> = runtime.block_on(async {
        let server = Server::new(Env::from_process(), SystemClock);
        let running = server.clone().serve(stdio()).await?;
        // Not awaited: the rescan runs while the host's calls are answered.
        drop(server.start_background_rescan());
        running.waiting().await?;
        Ok(())
    });
    // The host closed the connection: don't wait for a rescan still running. SQLite rolls back
    // its open transaction.
    runtime.shutdown_background();
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("aigrep-mcp: {e}");
            ExitCode::FAILURE
        }
    }
}
