//! Side effects the App asks for, as values (the TUI's test seam), and `enter`: cd on exit
//! through the shell hook. The binary's executor (`crate::effects`) performs them.

use std::path::{Path, PathBuf};

use aigrep_core::config::OnEnter;
use aigrep_core::hook::{self, LoginShell, Platform, Shell};
use aigrep_core::Env;

use super::{App, Modal, ToastKind};

/// Something only the outside world can do. `take_effects` hands over those asked for during
/// an event; `exit_effects` those to perform once the TUI has closed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// Put text on the clipboard.
    Copy(String),
    /// Append `text` to the rc file, unless it already holds a hook.
    AppendHook { rc: PathBuf, text: String },
    /// Write `dir` to the hook's cd file (on exit).
    Cd { file: PathBuf, dir: PathBuf },
    /// Run the harness in `dir` in this terminal, after the TUI has closed: `exec` on Unix,
    /// spawn, wait and exit with its code on Windows (on exit, last).
    Resume { dir: PathBuf, argv: Vec<String> },
    /// Open a new terminal pane (the argv from [`aigrep_core::actions::Pane::argv`]).
    OpenPane(Vec<String>),
    /// Open a folder in an editor: a GUI one detached, a terminal one with the TUI suspended.
    OpenEditor { argv: Vec<String>, gui: bool },
    /// Write an exported session to `path`, creating its folder.
    Export { path: PathBuf, text: String },
    /// Print `dir` on stdout, alone (on exit; "enter does: print path", for `cd "$(aigrep)"`).
    Print(PathBuf),
}

/// What the App knows about the shell hook, detected once at startup.
#[derive(Debug, Clone)]
pub struct HookEnv {
    /// `AIGREP_CD_FILE`: set exactly when this aigrep was started through the hook.
    pub cd_file: Option<PathBuf>,
    pub login: LoginShell,
    /// The modal's tabs, login shell first, each with its rc file.
    pub shells: Vec<(Shell, PathBuf)>,
    /// Whether `aigrep` is on `PATH` (the rc gets an `eval` line, else the static wrapper).
    pub aigrep_on_path: bool,
}

impl HookEnv {
    pub fn detect(env: &Env, platform: Platform) -> HookEnv {
        let login = LoginShell::detect(env, platform);
        let shells = login
            .tabs()
            .into_iter()
            .map(|sh| (sh, hook::rc_file(sh, platform, env)))
            .collect();
        HookEnv {
            cd_file: env.var(hook::CD_FILE_VAR).map(PathBuf::from),
            login,
            shells,
            aigrep_on_path: on_path("aigrep", env.var("PATH").unwrap_or_default()),
        }
    }
}

/// Whether `bin` (or `bin.exe`/`bin.cmd`) is a file in one of `path`'s folders.
fn on_path(bin: &str, path: &str) -> bool {
    std::env::split_paths(path).any(|dir| {
        ["", ".exe", ".cmd"]
            .iter()
            .any(|ext| dir.join(format!("{bin}{ext}")).is_file())
    })
}

/// Exit and hook state of a run.
#[derive(Debug, Default)]
pub(crate) struct ExitState {
    pub effects: Vec<Effect>,
    /// The folder the shell moves to when aigrep exits.
    pub pending_cd: Option<PathBuf>,
    /// The rc file this run appended the hook to.
    pub hook_added: Option<PathBuf>,
    /// The hook modal's tab, an index into [`HookEnv::shells`].
    pub tab: usize,
    /// The folder `enter` picked before the hook modal opened.
    pub picked: Option<PathBuf>,
    /// The resume to run once the TUI has closed (it replaces the pending cd).
    pub resume: Option<super::launch::PendingResume>,
    /// The folder `enter` picked to print on exit ("print path"); set, aigrep quits.
    pub print: Option<PathBuf>,
}

impl App {
    /// The effects asked for since the last call, to perform now.
    pub fn take_effects(&mut self) -> Vec<Effect> {
        std::mem::take(&mut self.exit.effects)
    }

    /// The effects to perform after the TUI has closed: the pending cd, when the hook is active.
    pub fn exit_effects(&self) -> Vec<Effect> {
        if let Some(r) = &self.exit.resume {
            return self.resume_effects(r);
        }
        if let Some(dir) = &self.exit.print {
            return vec![Effect::Print(dir.clone())];
        }
        match (&self.opts.hook.cd_file, &self.exit.pending_cd) {
            (Some(file), Some(dir)) => vec![Effect::Cd {
                file: file.clone(),
                dir: dir.clone(),
            }],
            _ => vec![],
        }
    }

    /// The executor couldn't perform `effect`.
    pub fn effect_failed(&mut self, effect: &Effect, error: &str) {
        let text = match effect {
            Effect::AppendHook { rc, .. } => {
                if self.exit.hook_added.as_deref() == Some(rc.as_path()) {
                    self.exit.hook_added = None;
                }
                format!("couldn't write {} · {error}", self.display_path(rc))
            }
            Effect::Copy(_) => format!("couldn't copy · {error}"),
            Effect::Cd { .. } => format!("couldn't cd · {error}"),
            Effect::Resume { argv, .. } => format!("couldn't resume {} · {error}", argv[0]),
            Effect::OpenPane(argv) => format!("couldn't open a pane · {} · {error}", argv[0]),
            Effect::OpenEditor { argv, .. } => format!("couldn't run {} · {error}", argv[0]),
            Effect::Export { path, .. } => {
                format!("couldn't write {} · {error}", self.display_path(path))
            }
            Effect::Print(_) => format!("couldn't print the path · {error}"),
        };
        self.show_toast(&text, ToastKind::Warn);
    }

    /// The pending cd, as shown (`~/…`).
    pub fn pending_cd(&self) -> Option<String> {
        self.exit
            .pending_cd
            .as_deref()
            .map(|p| self.display_path(p))
    }

    /// The rc file this run appended the hook to, as shown.
    pub fn hook_added(&self) -> Option<String> {
        self.exit
            .hook_added
            .as_deref()
            .map(|p| self.display_path(p))
    }

    /// The hook modal's selected shell and its rc file.
    pub fn hook_tab(&self) -> (Shell, &Path) {
        let (sh, rc) = &self.opts.hook.shells[self.exit.tab];
        (*sh, rc)
    }

    pub fn hook_shells(&self) -> Vec<Shell> {
        self.opts.hook.shells.iter().map(|(sh, _)| *sh).collect()
    }

    /// The line the hook modal shows and copies: `eval …`, or the static block.
    pub fn hook_line(&self) -> String {
        let (sh, _) = self.hook_tab();
        if self.opts.hook.aigrep_on_path {
            sh.init_line()
        } else {
            sh.rc_block(false)
        }
    }

    pub fn aigrep_on_path(&self) -> bool {
        self.opts.hook.aigrep_on_path
    }

    pub(crate) fn select_hook_tab(&mut self, i: usize) {
        self.exit.tab = i % self.opts.hook.shells.len();
    }

    /// `enter` on a hit, as `[actions] on_enter` says: cd on exit, copy the path, or print it.
    pub(crate) fn enter(&mut self) {
        match self.config.actions.on_enter {
            OnEnter::Cd => self.cd(),
            OnEnter::Copy => self.copy_path(),
            OnEnter::Print => self.print_path(),
        }
    }

    /// "print path": quit, and print the project on stdout once the TUI has closed.
    fn print_path(&mut self) {
        let Some(dir) = self.enter_project() else {
            return;
        };
        self.exit.print = Some(dir);
    }

    /// Whether `enter` asked aigrep to quit ("print path").
    pub(crate) fn printing(&self) -> bool {
        self.exit.print.is_some()
    }

    /// The selected hit's project for `enter`, if it has one that exists: else a toast, or the
    /// orphan modal.
    fn enter_project(&mut self) -> Option<PathBuf> {
        let pos = self.current()?;
        let project = self.session_at(pos).session.project.clone();
        let Some(dir) = project else {
            self.show_toast(
                "no project recorded · cd, editor and pane are off",
                ToastKind::Warn,
            );
            return None;
        };
        if !self.project_exists(&dir) {
            self.open_orphan();
            return None;
        }
        Some(dir)
    }

    /// `enter` with "cd on exit": cd into its project when aigrep exits (the prototype's
    /// `act('Enter')`).
    fn cd(&mut self) {
        let Some(dir) = self.enter_project() else {
            return;
        };
        let shown = self.display_path(&dir);
        if self.opts.hook.cd_file.is_some() {
            self.exit.pending_cd = Some(dir);
            let text = format!("on exit your shell will cd {shown} · q to quit now");
            return self.show_toast(&text, ToastKind::Good);
        }
        let copy = Effect::Copy(dir.display().to_string());
        if let LoginShell::Unsupported(name) = &self.opts.hook.login {
            let text =
                format!("{name} has no aigrep hook · path copied · supported: zsh bash fish pwsh");
            self.exit.effects.push(copy);
            return self.show_toast(&text, ToastKind::Warn);
        }
        if self.hook_in_rc() {
            self.exit.effects.push(copy);
            return self.show_toast(
                "this aigrep didn't start through the hook · path copied · run \"aigrep\"",
                ToastKind::Warn,
            );
        }
        self.exit.picked = Some(dir);
        self.exit.tab = 0;
        self.modals.push(Modal::Hook);
    }

    /// Whether the login shell's rc file (or the one this run appended to) holds a hook.
    pub(crate) fn hook_in_rc(&self) -> bool {
        let rc = &self.opts.hook.shells[0].1;
        self.exit.hook_added.is_some()
            || std::fs::read_to_string(rc).is_ok_and(|text| hook::has_hook(&text))
    }

    /// The hook modal's keys: `enter` appends, `c` copies the line, `tab` switches the shell.
    pub(crate) fn hook_key(&mut self, code: ratatui::crossterm::event::KeyCode) {
        use ratatui::crossterm::event::KeyCode;
        match code {
            KeyCode::Tab => self.select_hook_tab(self.exit.tab + 1),
            KeyCode::Char('c') => {
                self.exit.effects.push(Effect::Copy(self.hook_line()));
                self.show_toast("copied the hook line", ToastKind::Good);
            }
            KeyCode::Enter => {
                self.modals.pop();
                let (sh, rc) = self.hook_tab();
                let (rc, text) = (rc.to_path_buf(), sh.rc_block(self.opts.hook.aigrep_on_path));
                let shown = self.display_path(&rc);
                self.exit.effects.push(Effect::AppendHook {
                    rc: rc.clone(),
                    text,
                });
                let copied = if let Some(dir) = self.exit.picked.take() {
                    self.exit
                        .effects
                        .push(Effect::Copy(dir.display().to_string()));
                    " · path copied"
                } else {
                    ""
                };
                self.exit.hook_added = Some(rc);
                let text = format!(
                    "added to {shown}{copied} · start aigrep with \"aigrep\" in a new shell"
                );
                self.show_toast(&text, ToastKind::Good);
            }
            _ => {}
        }
    }

    /// The summary's tail: what changed, then the pending cd.
    pub(crate) fn summary_tail(&self) -> String {
        let changed = match self.hook_added() {
            Some(rc) => format!("added hook to {rc}"),
            None => "read-only, nothing changed".into(),
        };
        match self.pending_cd() {
            Some(dir) if self.opts.hook.cd_file.is_some() => format!("{changed} · cd {dir}"),
            _ => changed,
        }
    }
}
