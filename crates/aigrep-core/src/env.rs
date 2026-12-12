//! The injected environment. Adapters and the index never read the real process environment.

use std::collections::BTreeMap;
use std::path::PathBuf;

/// Home and data directories plus environment variables, as seen by aigrep.
#[derive(Debug, Clone)]
pub struct Env {
    home: PathBuf,
    data_dir: PathBuf,
    vars: BTreeMap<String, String>,
}

impl Env {
    /// `data_dir` is the platform data dir (the index goes in its `aigrep` folder unless
    /// `AIGREP_HOME` is set in `vars`).
    pub fn new(
        home: PathBuf,
        data_dir: PathBuf,
        vars: impl IntoIterator<Item = (String, String)>,
    ) -> Self {
        Env {
            home,
            data_dir,
            vars: vars.into_iter().collect(),
        }
    }

    /// The real environment of this process. Only the binary calls this.
    pub fn from_process() -> Self {
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
        let data_dir = dirs::data_dir().unwrap_or_else(|| home.join(".local/share"));
        Env::new(home, data_dir, std::env::vars())
    }

    pub fn home(&self) -> &PathBuf {
        &self.home
    }

    /// A variable, ignoring empty values.
    pub fn var(&self, name: &str) -> Option<&str> {
        self.vars
            .get(name)
            .map(String::as_str)
            .filter(|v| !v.is_empty())
    }

    fn aigrep_home(&self) -> Option<PathBuf> {
        self.var("AIGREP_HOME").map(PathBuf::from)
    }

    /// Where the index lives: `AIGREP_HOME`, else the platform data dir's `aigrep` folder.
    pub fn index_dir(&self) -> PathBuf {
        self.aigrep_home()
            .unwrap_or_else(|| self.data_dir.join("aigrep"))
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
