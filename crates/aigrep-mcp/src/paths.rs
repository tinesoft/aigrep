//! Paths as the MCP host passes them: resolved against the server's current directory, and shown
//! back with `~` for the home.

use std::path::{Component, Path, PathBuf};

use aigrep_core::Env;

/// `input` as an absolute path: `~` and `~/…` are the home, an absolute path stays as given,
/// anything else (`"."` included) is under `env`'s current directory. `.` and `..` components
/// are folded away without touching the file system.
pub(crate) fn resolve(env: &Env, input: &str) -> PathBuf {
    let path = if input == "~" {
        env.home().clone()
    } else if let Some(rest) = input
        .strip_prefix("~/")
        .or_else(|| input.strip_prefix("~\\"))
    {
        env.home().join(rest)
    } else {
        env.cwd().join(input) // an absolute input replaces the cwd
    };
    fold(&path)
}

/// `path` for reading: under the home it starts with `~`.
pub(crate) fn display(env: &Env, path: &Path) -> String {
    match path.strip_prefix(env.home()) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".into(),
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => path.display().to_string(),
    }
}

fn fold(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            c => out.push(c),
        }
    }
    out
}
