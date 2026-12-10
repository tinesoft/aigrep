//! `aig`, the short alias of `aigrep`.
//!
//! Two binaries, one program: both are thin `main`s over [`aigrep::run()`],
//! so `cargo install aigrep` installs both, and every release artifact (archives,
//! MSI, `@aigrep/*` npm packages) ships both. clap takes the usage name from
//! argv[0]. (Kept here, not in Cargo.toml: `nx release version` rewrites the
//! manifest and drops TOML comments.)

use std::process::ExitCode;

fn main() -> ExitCode {
    aigrep::run()
}
