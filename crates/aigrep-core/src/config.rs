//! `config.toml` (in [`Env::config_dir`]). Only the keys the core needs are read; unknown keys
//! (theme, accent, …) are ignored, and a missing or invalid file means the defaults.

use std::fs;
use std::path::PathBuf;

use serde::Deserialize;

use crate::Env;

/// Project roots walked when `config.toml` sets none: common code folders under the home.
const DEFAULT_ROOTS: &[&str] = &[
    "code",
    "Code",
    "src",
    "projects",
    "Projects",
    "dev",
    "Developer",
    "work",
    "workspace",
    "workspaces",
    "repos",
    "git",
    "github",
];

#[derive(Debug, Default, Deserialize)]
struct File {
    project_roots: Option<Vec<String>>,
    editor: Option<String>,
}

fn load(env: &Env) -> File {
    fs::read_to_string(env.config_dir().join("config.toml"))
        .ok()
        .and_then(|text| toml::from_str(&text).ok())
        .unwrap_or_default()
}

/// The folders searched for project-local stores (Aider): `project_roots` from `config.toml`
/// (`~` is the home, relative paths are under the home), else [`DEFAULT_ROOTS`].
pub fn project_roots(env: &Env) -> Vec<PathBuf> {
    match load(env).project_roots {
        Some(roots) => roots.iter().map(|r| expand(env, r)).collect(),
        None => DEFAULT_ROOTS.iter().map(|r| env.home().join(r)).collect(),
    }
}

/// `editor` from `config.toml` (`e` opens projects with it before `$VISUAL`/`$EDITOR`).
pub fn editor(env: &Env) -> Option<String> {
    load(env).editor.filter(|e| !e.trim().is_empty())
}

fn expand(env: &Env, root: &str) -> PathBuf {
    if root == "~" {
        return env.home().clone();
    }
    match root.strip_prefix("~/").or_else(|| root.strip_prefix("~\\")) {
        Some(rest) => env.home().join(rest),
        None => env.home().join(root), // an absolute path replaces the home
    }
}
