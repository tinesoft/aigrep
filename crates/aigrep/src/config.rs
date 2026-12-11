//! `~/.aigrep/config.toml` (or `$AIGREP_HOME/config.toml`): theme, accent, saved and recent
//! searches. Ported from aikill's `config.rs`. A missing or unreadable file means defaults; the
//! app only rewrites the file when the user changes something it stores, and keeps the keys it
//! doesn't own (`project_roots`, read by the core).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::theme::{Accent, ThemeMode};

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ui {
    #[serde(default)]
    pub theme: ThemeMode,
    #[serde(default)]
    pub accent: Accent,
}

/// A query the user kept (`ctrl-s`) or ran.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredSearch {
    pub query: String,
    /// `literal`, `regex` or `fuzzy`.
    #[serde(default = "literal")]
    pub mode: String,
    /// RFC 3339; set on recent searches.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
}

fn literal() -> String {
    "literal".into()
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub ui: Ui,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub saved: Vec<StoredSearch>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recent: Vec<StoredSearch>,
}

impl Config {
    /// Reads `path`; a missing or broken file gives the defaults.
    pub fn load(path: &Path) -> Config {
        fs::read_to_string(path)
            .ok()
            .and_then(|s| toml::from_str(&s).ok())
            .unwrap_or_default()
    }

    /// Writes the keys this struct owns, keeping every other key already in the file (the core
    /// reads `project_roots` from it).
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let invalid =
            |e: &dyn std::fmt::Display| io::Error::new(io::ErrorKind::InvalidData, e.to_string());
        let mut table: toml::Table = fs::read_to_string(path)
            .ok()
            .and_then(|s| toml::from_str(&s).ok())
            .unwrap_or_default();
        for key in ["ui", "saved", "recent"] {
            table.remove(key);
        }
        let own = toml::Table::try_from(self).map_err(|e| invalid(&e))?;
        table.extend(own);
        let text = toml::to_string_pretty(&table).map_err(|e| invalid(&e))?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, text)
    }
}

/// `config.toml` inside the config dir (`Env::config_dir`).
pub fn path_in(config_dir: &Path) -> PathBuf {
    config_dir.join("config.toml")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_theme_accent_and_searches() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = path_in(dir.path());
        assert_eq!(Config::load(&path), Config::default());

        let cfg = Config {
            ui: Ui {
                theme: ThemeMode::Light,
                accent: Accent::Amber,
            },
            saved: vec![StoredSearch {
                query: "flaky test after:7d".into(),
                mode: "literal".into(),
                at: None,
            }],
            recent: vec![],
        };
        cfg.save(&path).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("theme = \"light\""), "{text}");
        assert!(text.contains("accent = \"amber\""), "{text}");
        assert_eq!(Config::load(&path), cfg);
    }

    #[test]
    fn saving_keeps_the_keys_it_does_not_own() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = path_in(dir.path());
        fs::write(
            &path,
            "project_roots = [\"~/code\"]\n\n[ui]\ntheme = \"dark\"\n",
        )
        .unwrap();
        let mut cfg = Config::load(&path);
        cfg.ui.theme = ThemeMode::Light;
        cfg.save(&path).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("project_roots = [\"~/code\"]"), "{text}");
        assert_eq!(Config::load(&path).ui.theme, ThemeMode::Light);
    }

    #[test]
    fn a_broken_file_gives_the_defaults() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = path_in(dir.path());
        fs::write(&path, "ui = [nonsense").unwrap();
        assert_eq!(Config::load(&path), Config::default());
    }
}
