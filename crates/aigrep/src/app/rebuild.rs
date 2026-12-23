//! The launch modal (the prototype's `rebuild` and `rebuildExport`): the index must be rebuilt,
//! which would drop removed sessions (ADR 0007), so the user exports them first, rebuilds or
//! quits. It comes before the [`super::App`], which needs an open index: while it is up, nothing
//! has the index open.

use aigrep_core::config::Config;
use aigrep_core::{Aigrep, AtStake, Env, Error, RemovedSessions};
use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::Frame;

use super::{display_path, Click};
use crate::rebuild::typed_folder;
use crate::theme::Palette;
use crate::ui::hit::HitRegistry;
use crate::ui::text::plural;

/// The export folder the prompt suggests.
const EXPORT_DIR: &str = "~/Downloads/aigrep-removed";

/// What the launch modal does after an event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// Nothing decided yet.
    Wait,
    /// Leave the index as it is and exit.
    Quit,
    /// Rebuild ([`Aigrep::open_dropping_removed`]), then say this
    /// ([`super::App::announce_rebuild`]).
    Rebuild(String),
}

/// What the refused index holds.
#[derive(Debug, Clone)]
pub(crate) enum Stake {
    Removed { n: usize, sessions: RemovedSessions },
    Unreadable(String),
}

/// The export folder prompt.
#[derive(Debug, Clone, Default)]
pub(crate) struct Folder {
    pub(crate) typed: String,
    /// Why the last export failed.
    pub(crate) error: Option<String>,
}

pub struct RebuildPrompt {
    env: Env,
    pub(crate) stake: Stake,
    pub(crate) palette: Palette,
    /// The folder prompt, over the first modal.
    pub(crate) folder: Option<Folder>,
    pub(crate) hits: HitRegistry,
    pub(crate) tick: u64,
}

impl RebuildPrompt {
    /// The modal for the index `env` locates, which [`Aigrep::open`] refused over `at_stake`.
    pub fn new(
        env: Env,
        at_stake: AtStake,
        config: &Config,
        truecolor: bool,
    ) -> aigrep_core::Result<Self> {
        let stake = match at_stake {
            AtStake::Removed(n) => match Aigrep::describe_removed(&env) {
                Ok(sessions) => Stake::Removed { n, sessions },
                Err(Error::WouldDropRemoved(AtStake::Unreadable(why))) => Stake::Unreadable(why),
                Err(e) => return Err(e),
            },
            AtStake::Unreadable(why) => Stake::Unreadable(why),
        };
        Ok(RebuildPrompt {
            env,
            stake,
            palette: Palette::new(config.ui.theme, config.ui.accent, truecolor),
            folder: None,
            hits: HitRegistry::default(),
            tick: 0,
        })
    }

    pub fn draw(&mut self, frame: &mut Frame) {
        crate::ui::rebuild::draw(self, frame);
    }

    pub fn tick(&mut self) {
        self.tick += 1;
    }

    pub fn mouse(&mut self, ev: MouseEvent) -> Answer {
        if ev.kind != MouseEventKind::Down(MouseButton::Left) {
            return Answer::Wait;
        }
        match self.hits.hit(ev.column as i32, ev.row as i32) {
            Some(Click::Press(code)) => return self.key(KeyEvent::new(code, KeyModifiers::NONE)),
            Some(Click::ClearFolder) => self.clear_folder(),
            // Outside the box: back from the folder; the first modal has nothing to go back to.
            Some(Click::CloseModal) => self.folder = None,
            _ => {}
        }
        Answer::Wait
    }

    pub fn key(&mut self, ev: KeyEvent) -> Answer {
        if ev.kind == KeyEventKind::Release {
            return Answer::Wait;
        }
        if ev.modifiers.contains(KeyModifiers::CONTROL) {
            match ev.code {
                KeyCode::Char('c') => return Answer::Quit,
                KeyCode::Char('u') => self.clear_folder(),
                _ => {}
            }
            return Answer::Wait;
        }
        let Some(folder) = &mut self.folder else {
            return self.choose(ev.code);
        };
        match ev.code {
            KeyCode::Esc => self.folder = None,
            KeyCode::Enter => return self.export(),
            KeyCode::Backspace => {
                folder.typed.pop();
                folder.error = None;
            }
            KeyCode::Char(c) => {
                folder.typed.push(c);
                folder.error = None;
            }
            _ => {}
        }
        Answer::Wait
    }

    fn choose(&mut self, code: KeyCode) -> Answer {
        match (code, &self.stake) {
            (KeyCode::Enter, Stake::Removed { .. }) => {
                self.folder = Some(Folder {
                    typed: EXPORT_DIR.into(),
                    error: None,
                });
                Answer::Wait
            }
            (KeyCode::Char('r'), Stake::Removed { n, .. }) => Answer::Rebuild(format!(
                "index rebuilt · dropped {}",
                plural(*n, "removed session")
            )),
            (KeyCode::Char('r'), Stake::Unreadable(_)) => Answer::Rebuild("index rebuilt".into()),
            (KeyCode::Char('q') | KeyCode::Esc, _) => Answer::Quit,
            _ => Answer::Wait,
        }
    }

    fn clear_folder(&mut self) {
        if let Some(folder) = &mut self.folder {
            *folder = Folder::default();
        }
    }

    /// Exports to the typed folder: only once every file is written may the rebuild go on.
    fn export(&mut self) -> Answer {
        let Some(folder) = self.folder.as_mut().filter(|f| !f.is_blank()) else {
            return Answer::Wait;
        };
        let dir = typed_folder(&self.env, folder.typed.trim());
        let shown = display_path(self.env.home(), &dir);
        let error = match Aigrep::export_removed(&self.env, &dir) {
            Ok(files) => {
                let sessions = plural(files.len(), "removed session");
                return Answer::Rebuild(format!("index rebuilt · {sessions} exported to {shown}"));
            }
            Err(Error::CantWrite { .. }) => {
                format!("can't write to {shown} · nothing dropped, pick another folder")
            }
            Err(Error::WouldDropRemoved(AtStake::Unreadable(why))) => {
                format!("can't read the index · nothing dropped · {why}")
            }
            Err(e) => format!("nothing dropped · {e}"),
        };
        folder.error = Some(error);
        Answer::Wait
    }
}

impl Folder {
    pub(crate) fn is_blank(&self) -> bool {
        self.typed.trim().is_empty()
    }
}
