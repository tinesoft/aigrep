//! The launch modal (the prototype's `rebuild` and `rebuildExport`): the index must be rebuilt,
//! which would drop sessions for good (ADR 0007), so the user exports them first, rebuilds or
//! quits. It comes before the [`super::App`], which needs an open index: while it is up, nothing
//! has the index open.

use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

use aigrep_core::config::Config;
use aigrep_core::{Aigrep, AtStake, DroppedSessions, Env, Error};
use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::Frame;

use super::{display_path, Click};
use crate::rebuild::{typed_folder, EXPORT_DIR};
use crate::theme::Palette;
use crate::ui::hit::HitRegistry;
use crate::ui::text::plural;

/// What the launch modal does after an event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// Nothing decided yet.
    Wait,
    /// Leave the index as it is and exit.
    Quit,
    /// Rebuild ([`RebuildPrompt::open`]), then say this ([`super::App::announce_rebuild`]).
    Rebuild(String),
}

/// The export folder prompt.
#[derive(Debug, Clone, Default)]
pub(crate) struct Folder {
    pub(crate) typed: String,
    /// Why the last export failed.
    pub(crate) error: Option<String>,
    /// How many files the running export has written.
    pub(crate) written: Option<usize>,
}

/// What an export's thread sends back.
enum Export {
    /// This many files are written.
    Written(usize),
    Done(aigrep_core::Result<usize>),
}

pub struct RebuildPrompt {
    env: Env,
    pub(crate) at_stake: AtStake,
    pub(crate) palette: Palette,
    /// The folder prompt, over the first modal.
    pub(crate) folder: Option<Folder>,
    /// The export running, while `folder.written` is set.
    export: Option<Receiver<Export>>,
    pub(crate) hits: HitRegistry,
    pub(crate) tick: u64,
}

impl RebuildPrompt {
    /// The modal for the index `env` locates, which [`Aigrep::open`] refused over `at_stake`.
    pub fn new(env: Env, at_stake: AtStake, config: &Config, truecolor: bool) -> Self {
        RebuildPrompt {
            env,
            at_stake,
            palette: Palette::new(config.ui.theme, config.ui.accent, truecolor),
            folder: None,
            export: None,
            hits: HitRegistry::default(),
            tick: 0,
        }
    }

    /// After [`Answer::Rebuild`]: the index, rebuilt. `None` when more is at stake by now than the
    /// user agreed to: the modal asks again, over that.
    pub fn open(&mut self) -> aigrep_core::Result<Option<Aigrep>> {
        match Aigrep::open_dropping(self.env.clone(), &self.at_stake) {
            Err(Error::WouldDropRemoved(now)) => {
                self.at_stake = now;
                self.folder = None;
                Ok(None)
            }
            opened => opened.map(Some),
        }
    }

    pub fn draw(&mut self, frame: &mut Frame) {
        crate::ui::rebuild::draw(self, frame);
    }

    /// Also looks at the running export: it answers once every file is written.
    pub fn tick(&mut self) -> Answer {
        self.tick += 1;
        while let Some(export) = &self.export {
            let done = match export.try_recv() {
                Ok(Export::Written(n)) => {
                    if let Some(folder) = &mut self.folder {
                        folder.written = Some(n);
                    }
                    continue;
                }
                Ok(Export::Done(done)) => done,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    Err(Error::Io(std::io::Error::other("the export stopped")))
                }
            };
            self.export = None;
            return self.exported(done);
        }
        Answer::Wait
    }

    /// Whether an export is running: the only answer meanwhile is to quit.
    pub fn exporting(&self) -> bool {
        self.export.is_some()
    }

    pub fn mouse(&mut self, ev: MouseEvent) -> Answer {
        if ev.kind != MouseEventKind::Down(MouseButton::Left) {
            return Answer::Wait;
        }
        match self.hits.hit(ev.column as i32, ev.row as i32) {
            Some(Click::Press(KeyCode::Char('q'))) if self.exporting() => return Answer::Quit,
            _ if self.exporting() => {}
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
                KeyCode::Char('u') if !self.exporting() => self.clear_folder(),
                _ => {}
            }
            return Answer::Wait;
        }
        if self.exporting() {
            return Answer::Wait;
        }
        let Some(folder) = &mut self.folder else {
            return self.choose(ev.code);
        };
        match ev.code {
            KeyCode::Esc => self.folder = None,
            KeyCode::Enter => self.export(),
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
        match (code, &self.at_stake) {
            (KeyCode::Enter, AtStake::Sessions(_)) => {
                self.folder = Some(Folder {
                    typed: EXPORT_DIR.into(),
                    ..Folder::default()
                });
                Answer::Wait
            }
            (KeyCode::Char('r'), AtStake::Sessions(dropped)) => {
                Answer::Rebuild(format!("index rebuilt · dropped {}", counted(dropped)))
            }
            (KeyCode::Char('r'), AtStake::Unreadable(_)) => Answer::Rebuild("index rebuilt".into()),
            (KeyCode::Char('q') | KeyCode::Esc, _) => Answer::Quit,
            _ => Answer::Wait,
        }
    }

    fn clear_folder(&mut self) {
        if let Some(folder) = &mut self.folder {
            *folder = Folder::default();
        }
    }

    /// Starts exporting to the typed folder: only once every file is written may the rebuild go on
    /// ([`RebuildPrompt::tick`]).
    fn export(&mut self) {
        let AtStake::Sessions(dropped) = &self.at_stake else {
            return;
        };
        let Some(folder) = self.folder.as_mut().filter(|f| !f.is_blank()) else {
            return;
        };
        folder.error = None;
        folder.written = Some(0);
        let (env, dropped) = (self.env.clone(), dropped.clone());
        let dir = typed_folder(&env, folder.typed.trim());
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let mut written = |n| drop(tx.send(Export::Written(n)));
            let done = Aigrep::export_dropped(&env, &dropped, &dir, &mut written);
            let _ = tx.send(Export::Done(done.map(|files| files.len())));
        });
        self.export = Some(rx);
    }

    fn exported(&mut self, done: aigrep_core::Result<usize>) -> Answer {
        let (Some(folder), AtStake::Sessions(dropped)) = (&mut self.folder, &self.at_stake) else {
            return Answer::Wait;
        };
        folder.written = None;
        let dir = typed_folder(&self.env, folder.typed.trim());
        let shown = display_path(self.env.home(), &dir);
        let error = match done {
            Ok(files) => {
                let sessions = plural(files, dropped.noun());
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

/// `2 removed sessions`
pub(crate) fn counted(dropped: &DroppedSessions) -> String {
    plural(dropped.count(), dropped.noun())
}

impl Folder {
    pub(crate) fn is_blank(&self) -> bool {
        self.typed.trim().is_empty()
    }
}
