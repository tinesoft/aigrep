//! The injected environment. Adapters and the index never read the real process environment.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::config::IndexLocation;

/// Home and data directories plus environment variables, as seen by aigrep.
#[derive(Debug, Clone)]
pub struct Env {
    home: PathBuf,
    data_dir: PathBuf,
    cache_dir: PathBuf,
    cwd: PathBuf,
    location: IndexLocation,
    vars: BTreeMap<String, String>,
}

impl Env {
    /// `data_dir` is the platform data dir (the index goes in its `aigrep` folder unless
    /// `AIGREP_HOME` is set in `vars`). The cache dir is `~/.cache` until
    /// [`Env::with_cache_dir`].
    pub fn new(
        home: PathBuf,
        data_dir: PathBuf,
        vars: impl IntoIterator<Item = (String, String)>,
    ) -> Self {
        Env {
            cache_dir: home.join(".cache"),
            cwd: home.clone(),
            home,
            data_dir,
            location: IndexLocation::default(),
            vars: vars.into_iter().collect(),
        }
    }

    /// The platform cache dir, for `[index] location = "cache"`.
    pub fn with_cache_dir(mut self, cache_dir: PathBuf) -> Self {
        self.cache_dir = cache_dir;
        self
    }

    /// The current directory, which a front end resolves relative paths against. The home
    /// until set.
    pub fn with_cwd(mut self, cwd: PathBuf) -> Self {
        self.cwd = cwd;
        self
    }

    /// Which platform dir holds the index (`[index] location`); `AIGREP_HOME` still wins.
    pub fn with_index_location(mut self, location: IndexLocation) -> Self {
        self.location = location;
        self
    }

    /// This env with the index where `config.toml`'s `[index] location` puts it, as every front
    /// end reads it.
    pub fn configured(self) -> Self {
        let location = crate::config::Config::read(&self).index.location;
        self.with_index_location(location)
    }

    /// Which platform dir holds the index, as given to [`Env::with_index_location`].
    pub fn index_location(&self) -> IndexLocation {
        self.location
    }

    /// The real environment of this process. Only the binary calls this.
    pub fn from_process() -> Self {
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
        let data_dir = dirs::data_dir().unwrap_or_else(|| home.join(".local/share"));
        let cache_dir = dirs::cache_dir().unwrap_or_else(|| home.join(".cache"));
        let env = Env::new(home, data_dir, std::env::vars()).with_cache_dir(cache_dir);
        match std::env::current_dir() {
            Ok(cwd) => env.with_cwd(cwd),
            Err(_) => env,
        }
    }

    pub fn home(&self) -> &PathBuf {
        &self.home
    }

    /// See [`Env::with_cwd`].
    pub fn cwd(&self) -> &Path {
        &self.cwd
    }

    /// A variable, ignoring empty values.
    pub fn var(&self, name: &str) -> Option<&str> {
        self.vars
            .get(name)
            .map(String::as_str)
            .filter(|v| !v.is_empty())
    }

    /// `AIGREP_HOME`, which decides where the config and the index live.
    pub fn aigrep_home(&self) -> Option<PathBuf> {
        self.var("AIGREP_HOME").map(PathBuf::from)
    }

    /// Where the index lives: `AIGREP_HOME`, else the `aigrep` folder of the platform data dir
    /// or cache dir ([`Env::with_index_location`]).
    pub fn index_dir(&self) -> PathBuf {
        self.aigrep_home().unwrap_or_else(|| {
            match self.location {
                IndexLocation::Data => &self.data_dir,
                IndexLocation::Cache => &self.cache_dir,
            }
            .join("aigrep")
        })
    }

    /// The index file in [`Env::index_dir`].
    pub fn index_path(&self) -> PathBuf {
        self.index_dir().join("index.db")
    }

    /// Where the Semantic model lives: `AIGREP_HOME/semantic`, else the `aigrep/semantic` folder
    /// of the platform data dir, even when the index is in the cache dir (a large download the OS
    /// mustn't delete on its own).
    pub fn semantic_dir(&self) -> PathBuf {
        self.aigrep_home()
            .unwrap_or_else(|| self.data_dir.join("aigrep"))
            .join("semantic")
    }

    /// A path as the user wrote it: `~` and `~/…` are the home, a relative path is under the
    /// home, an absolute path stays as it is.
    pub fn expand(&self, value: &str) -> PathBuf {
        if value == "~" {
            return self.home.clone();
        }
        match value
            .strip_prefix("~/")
            .or_else(|| value.strip_prefix("~\\"))
        {
            Some(rest) => self.home.join(rest),
            None => self.home.join(value), // an absolute path replaces the home
        }
    }

    /// Where `config.toml` lives: `AIGREP_HOME`, else `~/.aigrep`.
    pub fn config_dir(&self) -> PathBuf {
        self.aigrep_home()
            .unwrap_or_else(|| self.home.join(".aigrep"))
    }
}
