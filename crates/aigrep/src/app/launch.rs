//! `r` resume, `w` pane, `e` editor, and the orphan modal (the prototype's `act` for those
//! keys). The commands come from `aigrep_core::actions`; the App only returns [`Effect`]s.

use std::path::{Path, PathBuf};

use aigrep_core::actions::{self, Editor, Pane, Resume};
use aigrep_core::config::Pane as PaneSetting;
use aigrep_core::hook::Platform;
use aigrep_core::{Env, ProjectInfo, SessionSummary};
use ratatui::crossterm::event::KeyCode;

use super::{App, Control, Effect, Modal, Screen, ToastKind};

/// What `r`, `w` and `e` need from the outside world, detected once at startup. The pane and
/// the editor also follow `config.toml`, which Settings changes while aig runs.
#[derive(Debug, Clone)]
pub struct ActionEnv {
    /// `$PATH`, to check the harness binary before leaving the TUI.
    pub path: String,
    /// The variables `w` (`$TMUX`, …) and `e` (`$VISUAL`, `$EDITOR`) read.
    pub env: Env,
    pub platform: Platform,
}

impl ActionEnv {
    pub fn detect(env: &Env, platform: Platform) -> ActionEnv {
        ActionEnv {
            path: env.var("PATH").unwrap_or_default().to_string(),
            env: env.clone(),
            platform,
        }
    }
}

/// How a session resumes: the command and the folder it runs in (the project, else the home).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResumePlan {
    pub argv: Vec<String>,
    pub dir: PathBuf,
}

/// A resume picked in a modal, run after the TUI closes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingResume {
    pub dir: PathBuf,
    pub argv: Vec<String>,
    /// Whether the folder goes to the hook's cd file first (not for `resume in ~`).
    pub cd: bool,
    /// `aigrep · resuming <session> in <harness> · <dir>`.
    pub line: String,
}

/// The session a modal acts on, picked when it opened.
#[derive(Debug, Clone)]
pub(crate) struct Target {
    pub session: SessionSummary,
    /// The orphan modal's project: its sessions, harnesses and when it was last seen.
    pub project: Option<ProjectInfo>,
}

impl App {
    /// The session the hit actions apply to: the reader's, else the selected hit's.
    pub(crate) fn acted_session(&self) -> Option<SessionSummary> {
        if self.screen == Screen::Reader {
            if let Some(r) = &self.reader {
                return Some(r.session.clone());
            }
        }
        let pos = self.current()?;
        Some(self.session_at(pos).session.clone())
    }

    /// The session's project when its folder is gone (`(no project)` is never an orphan).
    pub fn orphan_of(&self, s: &SessionSummary) -> Option<PathBuf> {
        s.project
            .as_deref()
            .filter(|p| p.is_absolute() && !self.project_exists(p))
            .map(Path::to_path_buf)
    }

    /// Checks each indexed project folder not checked yet (orphans): at startup, and after the
    /// indexer commits new sessions.
    pub(crate) fn check_projects(&mut self) {
        self.project_cache.take();
        self.heads.borrow_mut().clear();
        for p in self.core.projects().unwrap_or_default() {
            self.project_exists(&p.path);
        }
    }

    /// The session the resume or orphan modal is about.
    pub fn target(&self) -> Option<&SessionSummary> {
        self.target.as_ref().map(|t| &t.session)
    }

    pub(crate) fn target_project(&self) -> Option<&ProjectInfo> {
        self.target.as_ref().and_then(|t| t.project.as_ref())
    }

    /// Where `w` opens a pane: `[actions] pane`, if it is around.
    pub fn pane(&self) -> Option<Pane> {
        Pane::chosen(self.config.actions.pane, &self.opts.actions.env)
    }

    /// Why there is no pane: none around (or `off`), or the one asked for isn't running.
    pub fn pane_why(&self) -> String {
        let named = match self.config.actions.pane {
            PaneSetting::Auto | PaneSetting::Off => None,
            PaneSetting::Tmux => Some(Pane::Tmux),
            PaneSetting::Zellij => Some(Pane::Zellij),
            PaneSetting::Wezterm => Some(Pane::WezTerm),
            PaneSetting::WindowsTerminal => Some(Pane::WindowsTerminal),
        };
        match named {
            Some(p) => format!("{} is unavailable", p.name()),
            None => actions::PANE_WHY.to_string(),
        }
    }

    /// What `e` opens: `editor` from the config, then `$VISUAL`, `$EDITOR`, the opener.
    fn editor(&self) -> Editor {
        let a = &self.opts.actions;
        Editor::lookup(self.config.editor(), &a.env, a.platform)
    }

    /// `r`, `e`, `w` (and `enter`, in `cd`): an orphan opens the orphan modal.
    pub(crate) fn open_orphan(&mut self) {
        let Some(session) = self.acted_session() else {
            return;
        };
        let project = session.project.as_ref().and_then(|p| {
            self.core
                .projects()
                .ok()?
                .into_iter()
                .find(|info| &info.path == p)
        });
        self.target = Some(Target { session, project });
        self.modals.push(Modal::Orphan);
    }

    /// The hit's project folder for `e` and `w`, or why there is none (toast or orphan modal).
    fn folder(&mut self) -> Option<PathBuf> {
        let s = self.acted_session()?;
        let Some(dir) = s.project.clone() else {
            self.show_toast(
                "no project recorded · cd, editor and pane are off",
                ToastKind::Warn,
            );
            return None;
        };
        if self.orphan_of(&s).is_some() {
            self.open_orphan();
            return None;
        }
        Some(dir)
    }

    /// `r`: the resume modal, the orphan modal, or why it can't resume.
    pub(crate) fn resume(&mut self) {
        let Some(s) = self.acted_session() else {
            return;
        };
        if self.orphan_of(&s).is_some() {
            return self.open_orphan();
        }
        if let Resume::Off(why) = Resume::of(&s) {
            let name = s.harness_name();
            let text = format!("{name} can't resume this session · {why}");
            return self.show_toast(&text, ToastKind::Warn);
        }
        self.target = Some(Target {
            session: s,
            project: None,
        });
        self.modals.push(Modal::Resume);
    }

    /// `e`: the project in the editor.
    pub(crate) fn open_editor(&mut self) {
        let Some(dir) = self.folder() else {
            return;
        };
        let editor = self.editor();
        if editor.gui {
            let text = format!("opening {} in {}", self.display_path(&dir), editor.name());
            self.show_toast(&text, ToastKind::Info);
        }
        self.exit.effects.push(Effect::OpenEditor {
            argv: editor.open(&dir),
            gui: editor.gui,
        });
    }

    /// `w`: a new pane in the project.
    pub(crate) fn open_pane(&mut self) {
        let Some(dir) = self.folder() else {
            return;
        };
        let Some(pane) = self.pane() else {
            let text = format!("no pane · {}", self.pane_why());
            return self.show_toast(&text, ToastKind::Warn);
        };
        self.exit
            .effects
            .push(Effect::OpenPane(pane.argv(&dir, &[])));
        let text = format!(
            "opened a new {} pane in {}",
            pane.name(),
            self.display_path(&dir)
        );
        self.show_toast(&text, ToastKind::Info);
    }

    /// The target's resume command and folder, or why not.
    pub fn resume_plan(&self) -> Option<Result<ResumePlan, String>> {
        let s = self.target()?;
        let Resume::Command { template, .. } = Resume::of(s) else {
            return None;
        };
        let dir = s.project.clone().unwrap_or_else(|| self.opts.home.clone());
        Some(actions::resume_argv(template, s).map(|argv| ResumePlan { argv, dir }))
    }

    /// The command as shown and copied.
    pub fn resume_line(&self) -> Option<String> {
        match self.resume_plan()? {
            Ok(plan) => Some(actions::command_line(&plan.argv)),
            Err(_) => None,
        }
    }

    /// `argv[0]` is on `PATH`; otherwise the warn toast, and `false`.
    fn on_path(&mut self, argv: &[String]) -> bool {
        if actions::find_on_path(&argv[0], &self.opts.actions.path).is_some() {
            return true;
        }
        let text = format!("{} isn't on PATH · c copies the command", argv[0]);
        self.show_toast(&text, ToastKind::Warn);
        false
    }

    /// The plan, or a warn toast when the template can't be split.
    fn plan(&mut self) -> Option<ResumePlan> {
        match self.resume_plan()? {
            Ok(plan) => Some(plan),
            Err(e) => {
                self.show_toast(&format!("bad resume command · {e}"), ToastKind::Warn);
                None
            }
        }
    }

    /// Leaves the TUI to resume in `dir`; `cd` writes it to the hook's cd file first.
    fn start_resume(&mut self, ResumePlan { argv, dir }: ResumePlan, cd: bool) -> Control {
        let s = self.target().expect("a target");
        let id: String = s.key.id.chars().take(8).collect();
        let line = format!(
            "aigrep · resuming {id} in {} · {}",
            s.harness_name(),
            self.display_path(&dir)
        );
        self.modals.pop();
        self.exit.resume = Some(PendingResume {
            dir,
            argv,
            cd,
            line,
        });
        Control::Quit
    }

    /// The resume modal: `enter` resumes here, `w` in a new pane, `c` copies the command.
    pub(crate) fn resume_key(&mut self, code: KeyCode) -> Control {
        match code {
            KeyCode::Enter => {
                let Some(plan) = self.plan() else {
                    return Control::Continue;
                };
                if !self.on_path(&plan.argv) {
                    return Control::Continue;
                }
                let cd = self.target().is_some_and(|s| s.project.is_some());
                return self.start_resume(plan, cd);
            }
            KeyCode::Char('w') => {
                let Some(pane) = self.pane() else {
                    return Control::Continue;
                };
                let Some(ResumePlan { argv, dir }) = self.plan() else {
                    return Control::Continue;
                };
                if !self.on_path(&argv) {
                    return Control::Continue;
                }
                self.modals.pop();
                self.exit
                    .effects
                    .push(Effect::OpenPane(pane.argv(&dir, &argv)));
                let text = format!(
                    "resuming in a new {} pane · {}",
                    pane.name(),
                    self.display_path(&dir)
                );
                self.show_toast(&text, ToastKind::Info);
            }
            KeyCode::Char('c') => {
                if let Some(line) = self.resume_line() {
                    self.exit.effects.push(Effect::Copy(line.clone()));
                    self.show_toast(&format!("copied {line}"), ToastKind::Good);
                }
            }
            _ => {}
        }
        Control::Continue
    }

    /// Whether the orphan modal's `resume in ~` is on, or why it is off.
    pub fn resume_in_home(&self) -> Result<(), String> {
        let s = self.target().ok_or_else(String::new)?;
        match Resume::of(s) {
            Resume::Command {
                from_project: false,
                ..
            } => Ok(()),
            Resume::Command { .. } => Err(format!(
                "{} resumes only from the project folder",
                s.harness_name()
            )),
            Resume::Off(why) => Err(format!("resume: {why}")),
        }
    }

    /// The orphan modal: `a` copies `npx aikill`, `y` the path, `r` resumes in `~`.
    pub(crate) fn orphan_key(&mut self, code: KeyCode) -> Control {
        let Some(path) = self.target().and_then(|s| s.project.clone()) else {
            return Control::Continue;
        };
        match code {
            KeyCode::Char('a') => {
                self.modals.pop();
                self.exit.effects.push(Effect::Copy("npx aikill".into()));
                self.show_toast("copied npx aikill", ToastKind::Good);
            }
            KeyCode::Char('y') => {
                self.modals.pop();
                let shown = self.display_path(&path);
                self.exit
                    .effects
                    .push(Effect::Copy(path.display().to_string()));
                self.show_toast(&format!("copied {shown} (folder deleted)"), ToastKind::Good);
            }
            KeyCode::Char('r') if self.resume_in_home().is_ok() => {
                let Some(plan) = self.plan() else {
                    return Control::Continue;
                };
                if !self.on_path(&plan.argv) {
                    return Control::Continue;
                }
                let dir = self.opts.home.clone();
                return self.start_resume(ResumePlan { dir, ..plan }, false);
            }
            _ => {}
        }
        Control::Continue
    }

    /// The exit effects of a picked resume: the cd file (when the hook is active), then the
    /// resume itself.
    pub(crate) fn resume_effects(&self, r: &PendingResume) -> Vec<Effect> {
        let cd = match (&self.opts.hook.cd_file, r.cd) {
            (Some(file), true) => Some(Effect::Cd {
                file: file.clone(),
                dir: r.dir.clone(),
            }),
            _ => None,
        };
        cd.into_iter()
            .chain([Effect::Resume {
                dir: r.dir.clone(),
                argv: r.argv.clone(),
            }])
            .collect()
    }
}
