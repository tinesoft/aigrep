//! The actions model for leaving aig or handing a project to another program: resume argv
//! building, terminal panes and editors. Pure: the binary's executor runs what these return.
//! (The shell hook lives in [`crate::hook`].)

use std::path::{Path, PathBuf};

use crate::config;
use crate::hook::Platform;
use crate::{adapters, AdapterInfo, Env, ResumeSpec, SessionKind, SessionSummary};

/// Whether and how a session resumes (the prototype's `resOf`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resume {
    /// The template, and whether the harness resumes only from the project folder.
    Command {
        template: &'static str,
        from_project: bool,
    },
    /// Why it can't.
    Off(String),
}

impl Resume {
    /// Decided per session: from its store's descriptor, which a session can only switch off.
    pub fn of(s: &SessionSummary) -> Resume {
        if s.kind == SessionKind::Subagent || s.parent.is_some() {
            return Resume::Off("subagent · resume the parent session".into());
        }
        if let Some(why) = &s.resume_off {
            return Resume::Off(why.clone());
        }
        let Some(store) = info(s).and_then(|i| {
            i.stores
                .iter()
                .find(|st| st.id == s.store)
                .or(i.stores.first())
        }) else {
            return Resume::Off("no adapter".into());
        };
        match &store.resume {
            ResumeSpec::Unavailable { reason } => Resume::Off(reason.to_string()),
            ResumeSpec::Command { from_project, .. } if *from_project && s.project.is_none() => {
                Resume::Off("no project recorded".into())
            }
            ResumeSpec::Command {
                template,
                from_project,
            } => Resume::Command {
                template,
                from_project: *from_project,
            },
        }
    }

    pub fn off(&self) -> Option<&str> {
        match self {
            Resume::Off(why) => Some(why),
            Resume::Command { .. } => None,
        }
    }
}

/// The session's adapter info (name, stores).
pub fn info(s: &SessionSummary) -> Option<&'static AdapterInfo> {
    adapters::registry()
        .iter()
        .map(|a| a.info())
        .find(|i| i.id == s.key.harness)
}

/// The argv a resume runs: the template split with shell-words rules, then `{id}`, `{project}`
/// and `{source_path}` filled in each argument, so spaces in a value stay in one argument.
pub fn resume_argv(template: &str, s: &SessionSummary) -> Result<Vec<String>, String> {
    let words = shell_words::split(template).map_err(|e| e.to_string())?;
    let project = s
        .project
        .as_deref()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let source = s.source_path.display().to_string();
    Ok(words
        .into_iter()
        .map(|w| {
            w.replace("{id}", &s.key.id)
                .replace("{project}", &project)
                .replace("{source_path}", &source)
        })
        .collect())
}

/// An argv as a POSIX shell command line (shown and copied).
pub fn command_line(argv: &[String]) -> String {
    shell_words::join(argv)
}

/// Where `bin` is on `path` (`$PATH`), trying `.exe`/`.cmd`/`.bat` too; a `bin` with a folder
/// is checked as is.
pub fn find_on_path(bin: &str, path: &str) -> Option<PathBuf> {
    if bin.contains(['/', '\\']) {
        let p = PathBuf::from(bin);
        return p.is_file().then_some(p);
    }
    std::env::split_paths(path).find_map(|dir| {
        ["", ".exe", ".cmd", ".bat"]
            .iter()
            .map(|ext| dir.join(format!("{bin}{ext}")))
            .find(|p| p.is_file())
    })
}

/// The branch checked out in `dir` (`.git/HEAD`, or a worktree's `gitdir:`), if any.
pub fn checked_out_branch(dir: &Path) -> Option<String> {
    let git = dir.join(".git");
    let head = if git.is_file() {
        let text = std::fs::read_to_string(&git).ok()?;
        let gitdir = text.trim().strip_prefix("gitdir:")?.trim();
        dir.join(gitdir).join("HEAD")
    } else {
        git.join("HEAD")
    };
    let text = std::fs::read_to_string(head).ok()?;
    text.trim()
        .strip_prefix("ref: refs/heads/")
        .map(str::to_string)
}

/// Shown when no supported multiplexer or terminal is around.
pub const PANE_WHY: &str = "needs tmux, zellij, Windows Terminal or WezTerm";

/// A terminal that can open a new pane in a folder, in detection order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pane {
    Tmux,
    Zellij,
    WindowsTerminal,
    WezTerm,
}

impl Pane {
    /// `$TMUX`, then `$ZELLIJ`, `$WT_SESSION`, `$WEZTERM_PANE`.
    pub fn detect(env: &Env) -> Option<Pane> {
        [
            Pane::Tmux,
            Pane::Zellij,
            Pane::WindowsTerminal,
            Pane::WezTerm,
        ]
        .into_iter()
        .find(|pane| pane.running(env))
    }

    /// The pane `[actions] pane` asks for: auto, the first in detection order; a named one only
    /// while it is running; off, none.
    pub fn chosen(setting: config::Pane, env: &Env) -> Option<Pane> {
        let named = match setting {
            config::Pane::Auto => return Pane::detect(env),
            config::Pane::Off => return None,
            config::Pane::Tmux => Pane::Tmux,
            config::Pane::Zellij => Pane::Zellij,
            config::Pane::Wezterm => Pane::WezTerm,
            config::Pane::WindowsTerminal => Pane::WindowsTerminal,
        };
        Some(named).filter(|p| p.running(env))
    }

    /// Whether aig runs inside it (its variable is set).
    pub fn running(self, env: &Env) -> bool {
        let var = match self {
            Pane::Tmux => "TMUX",
            Pane::Zellij => "ZELLIJ",
            Pane::WindowsTerminal => "WT_SESSION",
            Pane::WezTerm => "WEZTERM_PANE",
        };
        env.var(var).is_some()
    }

    pub fn name(self) -> &'static str {
        match self {
            Pane::Tmux => "tmux",
            Pane::Zellij => "zellij",
            Pane::WindowsTerminal => "Windows Terminal",
            Pane::WezTerm => "WezTerm",
        }
    }

    /// The argv that opens a pane in `dir`, running `cmd` (or the shell when empty).
    pub fn argv(self, dir: &Path, cmd: &[String]) -> Vec<String> {
        let dir = dir.display().to_string();
        let (mut argv, sep): (Vec<&str>, bool) = match self {
            Pane::Tmux => (vec!["tmux", "split-window", "-h", "-c", &dir], false),
            Pane::Zellij => (vec!["zellij", "action", "new-pane", "--cwd", &dir], true),
            Pane::WindowsTerminal => (vec!["wt", "-w", "0", "sp", "-d", &dir], false),
            Pane::WezTerm => (vec!["wezterm", "cli", "split-pane", "--cwd", &dir], true),
        };
        if sep && !cmd.is_empty() {
            argv.push("--");
        }
        argv.into_iter()
            .map(str::to_string)
            .chain(cmd.iter().cloned())
            .collect()
    }
}

/// Editors that open their own window: spawned detached, the TUI keeps running.
const GUI_EDITORS: &[&str] = &[
    "code",
    "code-insiders",
    "codium",
    "cursor",
    "zed",
    "zeditor",
    "subl",
    "windsurf",
    "idea",
    "pycharm",
    "webstorm",
    "goland",
    "clion",
    "rustrover",
    "fleet",
    "gvim",
    "mvim",
    "atom",
    "mate",
    "bbedit",
    "kate",
    "gedit",
    "notepad",
    "notepad++",
    "open",
    "xdg-open",
    "explorer",
];

/// How `e` opens a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Editor {
    /// The program and its arguments, without the folder.
    pub argv: Vec<String>,
    /// A GUI editor (detached); otherwise a terminal editor (the TUI is suspended).
    pub gui: bool,
}

impl Editor {
    /// `editor` from `config.toml`, then `$VISUAL`, `$EDITOR`, then the platform opener; split
    /// with shell-words so `code --wait` works.
    pub fn lookup(configured: Option<&str>, env: &Env, platform: Platform) -> Editor {
        let opener = match platform {
            Platform::MacOs => "open",
            Platform::Linux => "xdg-open",
            Platform::Windows => "explorer",
        };
        let argv = [configured, env.var("VISUAL"), env.var("EDITOR")]
            .into_iter()
            .flatten()
            .filter_map(|v| split(v, platform))
            .find(|argv| !argv.is_empty())
            .unwrap_or_else(|| vec![opener.to_string()]);
        let gui = GUI_EDITORS.contains(&program_name(&argv[0]).as_str());
        Editor { argv, gui }
    }

    /// The program's name (`code` for `/usr/bin/code`, `Code.exe`).
    pub fn name(&self) -> String {
        program_name(&self.argv[0])
    }

    /// The argv that opens `dir`.
    pub fn open(&self, dir: &Path) -> Vec<String> {
        let mut argv = self.argv.clone();
        argv.push(dir.display().to_string());
        argv
    }
}

/// shell-words, except that a backslash is a path separator on Windows.
fn split(v: &str, platform: Platform) -> Option<Vec<String>> {
    if platform == Platform::Windows {
        shell_words::split(&v.replace('\\', "\\\\")).ok()
    } else {
        shell_words::split(v).ok()
    }
}

fn program_name(p: &str) -> String {
    let base = p.rsplit(['/', '\\']).next().unwrap_or(p).to_lowercase();
    base.strip_suffix(".exe")
        .or_else(|| base.strip_suffix(".cmd"))
        .unwrap_or(&base)
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{HarnessId, SessionKey};
    use chrono::Utc;

    fn session(h: HarnessId, id: &str, project: Option<&str>) -> SessionSummary {
        SessionSummary {
            key: SessionKey {
                harness: h,
                id: id.into(),
            },
            synthetic_id: false,
            store: "cli".into(),
            source_path: PathBuf::from("/home/me/My Code/.aider.chat.history.md"),
            project: project.map(PathBuf::from),
            title: None,
            branch: None,
            models: vec![],
            started: Utc::now(),
            updated: Utc::now(),
            kind: SessionKind::Main,
            parent: None,
            resume_off: None,
        }
    }

    fn env(vars: &[(&str, &str)]) -> Env {
        Env::new(
            "/home/me".into(),
            "/home/me/.local/share".into(),
            vars.iter().map(|(k, v)| (k.to_string(), v.to_string())),
        )
    }

    #[test]
    fn placeholders_are_filled_per_argument_after_splitting() {
        let s = session(HarnessId::Aid, "a b", Some("/home/me/My Code"));
        let argv = resume_argv(
            "aider --restore-chat-history --chat-history-file {source_path}",
            &s,
        )
        .unwrap();
        assert_eq!(
            argv,
            [
                "aider",
                "--restore-chat-history",
                "--chat-history-file",
                "/home/me/My Code/.aider.chat.history.md"
            ]
        );
        let argv = resume_argv("agent --resume {id} '--workspace={project}'", &s).unwrap();
        assert_eq!(
            argv,
            ["agent", "--resume", "a b", "--workspace=/home/me/My Code"]
        );
        assert_eq!(
            command_line(&argv),
            "agent --resume 'a b' '--workspace=/home/me/My Code'"
        );
    }

    #[test]
    fn resume_is_decided_per_session() {
        let cla = session(HarnessId::Cla, "abc", Some("/p"));
        assert_eq!(
            Resume::of(&cla),
            Resume::Command {
                template: "claude --resume {id}",
                from_project: true
            }
        );
        let none = session(HarnessId::Cla, "abc", None);
        assert_eq!(Resume::of(&none).off(), Some("no project recorded"));
        let mut sub = cla.clone();
        sub.kind = SessionKind::Subagent;
        assert_eq!(
            Resume::of(&sub).off(),
            Some("subagent · resume the parent session")
        );
        let mut off = cla.clone();
        off.resume_off = Some("ide session".into());
        assert_eq!(Resume::of(&off).off(), Some("ide session"));
    }

    #[test]
    fn the_first_pane_in_detection_order_wins() {
        assert_eq!(Pane::detect(&env(&[])), None);
        let both = env(&[
            ("WEZTERM_PANE", "0"),
            ("TMUX", "/tmp/tmux-1000/default,1,0"),
        ]);
        assert_eq!(Pane::detect(&both), Some(Pane::Tmux));
        assert_eq!(
            Pane::detect(&env(&[("WT_SESSION", "x"), ("WEZTERM_PANE", "0")])),
            Some(Pane::WindowsTerminal)
        );
        let dir = Path::new("/p q");
        let cmd = vec!["claude".to_string(), "--resume".into(), "abc".into()];
        assert_eq!(
            Pane::Tmux.argv(dir, &cmd),
            [
                "tmux",
                "split-window",
                "-h",
                "-c",
                "/p q",
                "claude",
                "--resume",
                "abc"
            ]
        );
        assert_eq!(
            Pane::Zellij.argv(dir, &cmd),
            ["zellij", "action", "new-pane", "--cwd", "/p q", "--", "claude", "--resume", "abc"]
        );
        assert_eq!(
            Pane::WindowsTerminal.argv(dir, &[]),
            ["wt", "-w", "0", "sp", "-d", "/p q"]
        );
        assert_eq!(
            Pane::WezTerm.argv(dir, &[]),
            ["wezterm", "cli", "split-pane", "--cwd", "/p q"]
        );
    }

    #[test]
    fn the_editor_comes_from_config_then_visual_then_editor_then_the_opener() {
        let vars = env(&[("VISUAL", "code --wait"), ("EDITOR", "vim")]);
        let ed = Editor::lookup(Some("nvim -p"), &vars, Platform::Linux);
        assert_eq!(
            ed,
            Editor {
                argv: vec!["nvim".into(), "-p".into()],
                gui: false
            }
        );
        let ed = Editor::lookup(None, &vars, Platform::Linux);
        assert_eq!(ed.argv, ["code", "--wait"]);
        assert!(ed.gui);
        assert_eq!(ed.open(Path::new("/p q")), ["code", "--wait", "/p q"]);
        let ed = Editor::lookup(None, &env(&[("EDITOR", "/usr/bin/vim")]), Platform::Linux);
        assert_eq!((ed.name(), ed.gui), ("vim".into(), false));
        let ed = Editor::lookup(None, &env(&[]), Platform::MacOs);
        assert_eq!((ed.argv, ed.gui), (vec!["open".into()], true));
        let ed = Editor::lookup(None, &env(&[]), Platform::Windows);
        assert_eq!(ed.argv, ["explorer"]);
        let ed = Editor::lookup(
            None,
            &env(&[("EDITOR", r"C:\Tools\Code.exe")]),
            Platform::Windows,
        );
        assert_eq!(ed.argv, [r"C:\Tools\Code.exe"]);
        assert!(ed.gui);
    }

    #[test]
    fn binaries_are_found_on_path() {
        let a = tempfile::TempDir::new().unwrap();
        let b = tempfile::TempDir::new().unwrap();
        std::fs::write(b.path().join("claude"), "").unwrap();
        std::fs::write(b.path().join("codex.cmd"), "").unwrap();
        let path = std::env::join_paths([a.path(), b.path()]).unwrap();
        let path = path.to_str().unwrap();
        assert_eq!(find_on_path("claude", path), Some(b.path().join("claude")));
        assert_eq!(
            find_on_path("codex", path),
            Some(b.path().join("codex.cmd"))
        );
        assert_eq!(find_on_path("aider", path), None);
    }

    #[test]
    fn the_checked_out_branch_is_read_from_git_head() {
        let d = tempfile::TempDir::new().unwrap();
        assert_eq!(checked_out_branch(d.path()), None);
        std::fs::create_dir(d.path().join(".git")).unwrap();
        std::fs::write(d.path().join(".git/HEAD"), "ref: refs/heads/fix/retry\n").unwrap();
        assert_eq!(checked_out_branch(d.path()), Some("fix/retry".into()));
        let wt = tempfile::TempDir::new().unwrap();
        std::fs::write(
            wt.path().join(".git"),
            format!("gitdir: {}\n", d.path().join(".git").display()),
        )
        .unwrap();
        assert_eq!(checked_out_branch(wt.path()), Some("fix/retry".into()));
    }
}
