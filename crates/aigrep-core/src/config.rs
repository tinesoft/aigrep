//! `config.toml` in [`Env::config_dir`] (`~/.aigrep` or `$AIGREP_HOME`): one typed file for the
//! core and the TUI. The core reads `project_roots` and `editor`; the TUI reads and writes the
//! theme, the accent and the saved and recent searches. Each setting reads on its own: a bad
//! value gives that setting's default and the rest of the file still applies; only a missing
//! file, or one that isn't TOML, means all the defaults. Saving writes in place, leaves out
//! settings at their default, keeps every key this struct doesn't know and the user's comments,
//! and refuses to write over a file that isn't TOML.
//!
//! Adding a setting: a field (in a table struct such as [`Ui`], or a new one listed in
//! `OWNED`) with `#[serde(default, deserialize_with = "or_default", skip_serializing_if =
//! "is_default")]` and a `Default` type. Nothing else changes.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use toml_edit::{DocumentMut, Item};

use crate::{Env, MatchMode};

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

/// `config.toml` inside the config dir.
pub fn path(env: &Env) -> PathBuf {
    env.config_dir().join("config.toml")
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
}

impl ThemeMode {
    pub fn toggled(self) -> Self {
        match self {
            ThemeMode::Dark => ThemeMode::Light,
            ThemeMode::Light => ThemeMode::Dark,
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Accent {
    #[default]
    Teal,
    Indigo,
    Amber,
}

impl Accent {
    /// `T` cycles teal → indigo → amber.
    pub fn next(self) -> Self {
        match self {
            Accent::Teal => Accent::Indigo,
            Accent::Indigo => Accent::Amber,
            Accent::Amber => Accent::Teal,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Accent::Teal => "teal",
            Accent::Indigo => "indigo",
            Accent::Amber => "amber",
        }
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ui {
    #[serde(
        default,
        deserialize_with = "or_default",
        skip_serializing_if = "is_default"
    )]
    pub theme: ThemeMode,
    #[serde(
        default,
        deserialize_with = "or_default",
        skip_serializing_if = "is_default"
    )]
    pub accent: Accent,
}

/// A query the user kept (`ctrl-s`) or ran.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredSearch {
    pub query: String,
    /// `literal`, `regex` or `fuzzy` in the file; an unknown mode reads as literal.
    #[serde(default, deserialize_with = "mode_or_literal")]
    pub mode: MatchMode,
    /// RFC 3339; set on recent searches.
    #[serde(
        default,
        deserialize_with = "or_default",
        skip_serializing_if = "Option::is_none"
    )]
    pub at: Option<String>,
}

fn mode_or_literal<'de, D: serde::Deserializer<'de>>(d: D) -> Result<MatchMode, D::Error> {
    let name = String::deserialize(d)?;
    Ok(MatchMode::from_name(&name).unwrap_or_default())
}

/// Reads one setting on its own: a value of the wrong type or out of its choices gives that
/// setting's default, and the rest of the file still loads.
fn or_default<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned + Default,
{
    let value = toml::Value::deserialize(d)?;
    Ok(value.try_into().unwrap_or_default())
}

/// A setting at its default isn't written, so the file only holds what the user chose.
fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

/// Reads a list entry by entry, leaving out the entries that don't read.
fn readable_entries<'de, D, T>(d: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    Ok(match toml::Value::deserialize(d)? {
        toml::Value::Array(entries) => entries
            .into_iter()
            .filter_map(|e| e.try_into().ok())
            .collect(),
        _ => Vec::new(),
    })
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Config {
    /// Folders searched for project-local stores (Aider); see [`Config::project_roots`].
    #[serde(
        default,
        deserialize_with = "or_default",
        skip_serializing_if = "Option::is_none"
    )]
    pub project_roots: Option<Vec<String>>,
    /// What `e` opens projects with, before `$VISUAL`/`$EDITOR`.
    #[serde(
        default,
        deserialize_with = "or_default",
        skip_serializing_if = "Option::is_none"
    )]
    pub editor: Option<String>,
    #[serde(
        default,
        deserialize_with = "or_default",
        skip_serializing_if = "is_default"
    )]
    pub ui: Ui,
    #[serde(
        default,
        deserialize_with = "readable_entries",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub saved: Vec<StoredSearch>,
    #[serde(
        default,
        deserialize_with = "readable_entries",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub recent: Vec<StoredSearch>,
}

/// The keys [`Config`] owns: saving replaces these and keeps the rest of the file.
const OWNED: [&str; 5] = ["project_roots", "editor", "ui", "saved", "recent"];

impl Config {
    /// Reads `path`. Each setting reads on its own: a bad value gives that setting's default
    /// and the rest still loads. A missing file, or one that isn't TOML, gives the defaults.
    pub fn load(path: &Path) -> Config {
        fs::read_to_string(path)
            .ok()
            .and_then(|s| Config::parse(&s))
            .unwrap_or_default()
    }

    fn parse(text: &str) -> Option<Config> {
        toml::from_str(text).ok()
    }

    /// Reads the file at [`path`].
    pub fn read(env: &Env) -> Config {
        Config::load(&path(env))
    }

    /// Writes the keys this struct owns into the file as it stands, so the user's comments,
    /// layout and every key this struct doesn't know survive. A key the file already holds is
    /// left as written while it still reads as the value being saved (a default written by hand,
    /// a bad value that fell back to the default); otherwise a setting at its default is left
    /// out. Refuses to write over a file that isn't TOML.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let invalid =
            |e: &dyn std::fmt::Display| io::Error::new(io::ErrorKind::InvalidData, e.to_string());
        let mut doc = match fs::read_to_string(path) {
            // `load` read a file that isn't TOML as the defaults: writing those back would
            // wipe what the user wrote, so leave the file for them to fix.
            Ok(text) => text.parse::<DocumentMut>().map_err(|e| invalid(&e))?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => DocumentMut::new(),
            Err(e) => return Err(e),
        };
        let own = toml::to_string(self)
            .map_err(|e| invalid(&e))?
            .parse::<DocumentMut>()
            .map_err(|e| invalid(&e))?;
        // Whether the file's `old` at `keys` reads as what is being saved.
        let reads_the_same = |keys: &[String], old: &Item| {
            let mut trial = own.clone();
            let mut slot = trial.as_item_mut();
            for k in keys {
                slot = &mut slot[k.as_str()];
            }
            *slot = old.clone();
            Config::parse(&trial.to_string()).as_ref() == Some(self)
        };
        for key in OWNED {
            let mut keys = vec![key.to_string()];
            match (doc.get_mut(key), own.get(key)) {
                (Some(old), Some(new)) => merge(old, new.clone(), &mut keys, &reads_the_same),
                (Some(old), None) => {
                    if !reads_the_same(&keys, old) {
                        doc.remove(key);
                    }
                }
                (None, Some(new)) => {
                    doc.insert(key, new.clone());
                }
                (None, None) => {}
            }
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, doc.to_string())
    }

    /// The folders searched for project-local stores: `project_roots` (`~` is the home,
    /// relative paths are under the home), else common code folders under the home.
    pub fn project_roots(&self, env: &Env) -> Vec<PathBuf> {
        match &self.project_roots {
            Some(roots) => roots.iter().map(|r| env.expand(r)).collect(),
            None => DEFAULT_ROOTS.iter().map(|r| env.home().join(r)).collect(),
        }
    }

    /// `editor`, unless blank.
    pub fn editor(&self) -> Option<&str> {
        self.editor.as_deref().filter(|e| !e.trim().is_empty())
    }
}

/// Asks whether the file's item at a key path already reads as the value being saved.
type ReadsTheSame<'a> = &'a dyn Fn(&[String], &Item) -> bool;

/// Puts `new` (at the key path `keys`) in place of `old`, keeping `old`'s comments and spacing
/// wherever the two still line up: tables key by key, arrays of tables entry by entry, and
/// whatever in `old` still `reads_the_same` untouched.
fn merge(old: &mut Item, new: Item, keys: &mut Vec<String>, reads_the_same: ReadsTheSame) {
    match (old, new) {
        (Item::Table(old), Item::Table(new)) => {
            let gone: Vec<String> = old
                .iter()
                .map(|(k, _)| k.to_string())
                .filter(|k| !new.contains_key(k))
                .collect();
            for k in gone {
                keys.push(k);
                if !reads_the_same(keys, &old[keys[keys.len() - 1].as_str()]) {
                    old.remove(&keys[keys.len() - 1]);
                }
                keys.pop();
            }
            for (k, item) in new {
                match old.get_mut(&k) {
                    Some(o) => {
                        keys.push(k.to_string());
                        merge(o, item, keys, reads_the_same);
                        keys.pop();
                    }
                    None => {
                        old.insert(&k, item);
                    }
                }
            }
        }
        (Item::ArrayOfTables(old), Item::ArrayOfTables(new)) if old.len() == new.len() => {
            for (o, n) in old.iter_mut().zip(new) {
                let mut o_item = Item::Table(std::mem::take(o));
                // Entries are matched by position, not by key: only unchanged values are kept.
                merge(&mut o_item, Item::Table(n), &mut Vec::new(), &|_, _| false);
                if let Item::Table(t) = o_item {
                    *o = t;
                }
            }
        }
        (Item::Value(old), Item::Value(new)) => {
            if bare(old) != bare(&new) && !reads_the_same(keys, &Item::Value(old.clone())) {
                let decor = old.decor().clone();
                *old = new;
                *old.decor_mut() = decor;
            }
        }
        (old, new) => {
            if !reads_the_same(keys, old) {
                *old = new;
            }
        }
    }
}

/// A value as TOML text, without its comments and spacing.
fn bare(v: &toml_edit::Value) -> String {
    let mut v = v.clone();
    v.decor_mut().clear();
    v.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path_in(dir: &Path) -> PathBuf {
        dir.join("config.toml")
    }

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
                mode: MatchMode::Literal,
                at: None,
            }],
            editor: Some("zed".into()),
            ..Config::default()
        };
        cfg.save(&path).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("theme = \"light\""), "{text}");
        assert!(text.contains("accent = \"amber\""), "{text}");
        assert_eq!(Config::load(&path), cfg);
    }

    #[test]
    fn saving_keeps_the_keys_it_does_not_know() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = path_in(dir.path());
        fs::write(
            &path,
            "project_roots = [\"~/code\"]\nfuture = 3\n\n[ui]\ntheme = \"dark\"\n\n[later]\nx = 1\n",
        )
        .unwrap();
        let mut cfg = Config::load(&path);
        assert_eq!(cfg.project_roots, Some(vec!["~/code".to_string()]));
        cfg.ui.theme = ThemeMode::Light;
        cfg.save(&path).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("project_roots = [\"~/code\"]"), "{text}");
        assert!(text.contains("future = 3"), "{text}");
        assert!(text.contains("[later]"), "{text}");
        assert_eq!(Config::load(&path).ui.theme, ThemeMode::Light);
    }

    #[test]
    fn an_unknown_search_mode_reads_as_literal() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = path_in(dir.path());
        fs::write(
            &path,
            "[[saved]]\nquery = \"a\"\nmode = \"semantic\"\n\n[[saved]]\nquery = \"b\"\nmode = \"regex\"\n",
        )
        .unwrap();
        let modes: Vec<MatchMode> = Config::load(&path).saved.iter().map(|s| s.mode).collect();
        assert_eq!(modes, [MatchMode::Literal, MatchMode::Regex]);
    }

    #[test]
    fn a_broken_file_gives_the_defaults() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = path_in(dir.path());
        fs::write(&path, "ui = [nonsense").unwrap();
        assert_eq!(Config::load(&path), Config::default());
    }
}
