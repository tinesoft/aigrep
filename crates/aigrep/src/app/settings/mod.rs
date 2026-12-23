//! The Settings screen (`s`, the prototype's `settingsRows`): one table of settings, by section,
//! drives the rows, the keys, the About box and the `config.toml` preview.
//!
//! Adding a setting: one [`Setting`] entry in its section's file (`appearance.rs`, `search.rs`,
//! `index.rs`, `privacy.rs`, `actions.rs`), in the order the screen lists it. The screen saves
//! the config after a step that changed it.

mod actions;
mod appearance;
mod index;
mod privacy;
mod search;

use ratatui::crossterm::event::KeyCode;

use super::{layout_key, App, Modal, Screen};

/// One row of the Settings screen.
pub(crate) struct Setting {
    /// The `config.toml` line the row writes, as [`aigrep_core::config::Line::Entry`]'s `path`
    /// (`ui.theme`, `editor`); `None` for a row that isn't saved.
    pub key: Option<&'static str>,
    pub label: &'static str,
    /// The About box's sentence.
    pub desc: &'static str,
    /// The current value, read from the App.
    pub value: fn(&App) -> Value,
    /// Moves to the next (`+1`) or previous (`-1`) value, wrapping round, or runs the row.
    pub step: fn(&mut App, i32),
}

/// A row's value as shown.
pub(crate) struct Value {
    pub text: String,
    pub tone: Tone,
}

/// How a value is coloured (the prototype's `ok` and `warnOff`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tone {
    /// A choice: accent while selected, else dim.
    Choice,
    /// On, or a good state: green while selected.
    On,
    /// Off: faint.
    Off,
    /// Off, and worth a warning: the warning colour.
    OffWarn,
}

impl Value {
    pub fn choice(text: impl Into<String>) -> Value {
        Value {
            text: text.into(),
            tone: Tone::Choice,
        }
    }

    /// `[✓] on` or `[ ] off`.
    pub fn flag(on: bool) -> Value {
        Value {
            text: if on { "[✓] on" } else { "[ ] off" }.into(),
            tone: if on { Tone::On } else { Tone::Off },
        }
    }

    /// [`Value::flag`], in the warning colour when off.
    pub fn flag_warn(on: bool) -> Value {
        Value {
            tone: if on { Tone::On } else { Tone::OffWarn },
            ..Value::flag(on)
        }
    }
}

/// The choice `d` steps away from `cur` in `all`, wrapping round.
pub(crate) fn cycle<T: Copy + PartialEq>(all: &[T], cur: T, d: i32) -> T {
    let n = all.len() as i32;
    let i = all.iter().position(|&x| x == cur).unwrap_or(0) as i32;
    all[(i + d).rem_euclid(n) as usize]
}

/// The sections, in screen order.
const SECTIONS: [(&str, &[Setting]); 5] = [
    ("Appearance", appearance::ROWS),
    ("Search", search::ROWS),
    ("Index", index::ROWS),
    ("Privacy", privacy::ROWS),
    ("Actions", actions::ROWS),
];

/// A line of the settings list: a section heading or a setting.
pub(crate) enum Entry {
    Section(&'static str),
    Row(&'static Setting),
}

/// Every section's heading followed by its settings.
pub(crate) fn entries() -> Vec<Entry> {
    SECTIONS
        .iter()
        .flat_map(|(name, rows)| {
            std::iter::once(Entry::Section(name)).chain(rows.iter().map(Entry::Row))
        })
        .collect()
}

/// Every setting, in screen order (what the selection indexes).
pub(crate) fn settings() -> Vec<&'static Setting> {
    SECTIONS.iter().flat_map(|(_, rows)| rows.iter()).collect()
}

#[derive(Debug, Default)]
pub(crate) struct SettingsState {
    /// The selected setting, by index into [`settings`].
    pub sel: usize,
    /// First visible line of the list (kept in view by the draw pass).
    pub scroll: usize,
    /// The screen `esc` returns to.
    pub back: Option<Screen>,
    /// A custom `editor` from the file, kept in the editor row's cycle once stepped away from.
    pub custom_editor: Option<String>,
}

impl App {
    /// `s`, the footer button: opens Settings, or leaves it when open.
    pub(super) fn toggle_settings(&mut self) {
        if self.screen == Screen::Settings {
            self.close_settings();
        } else {
            self.open_settings();
        }
    }

    pub(super) fn open_settings(&mut self) {
        if self.screen == Screen::Settings {
            return;
        }
        self.settings.back = Some(match self.screen {
            Screen::Splash => Screen::Results,
            other => other,
        });
        self.screen = Screen::Settings;
        self.focus = false;
        self.read_removed_setting();
        actions::remember_custom_editor(self);
    }

    /// The results layout row: the layout Settings returns to (when it is one) follows the new
    /// default.
    pub(super) fn follow_default_layout(&mut self) {
        let Some(Screen::Results | Screen::Split | Screen::Tree | Screen::Timeline) =
            self.settings.back
        else {
            return;
        };
        self.open_layout(layout_key(self.config.ui.layout));
        self.settings.back = Some(self.screen);
        self.screen = Screen::Settings;
    }

    pub(super) fn close_settings(&mut self) {
        self.screen = self.settings.back.take().unwrap_or(Screen::Results);
        // Back on Start is typing again.
        self.focus = self.screen == Screen::Start;
    }

    /// The selected setting.
    pub(crate) fn setting(&self) -> Option<&'static Setting> {
        settings().get(self.settings.sel).copied()
    }

    /// Steps the selected setting by `d`, and saves the config if that changed it.
    fn step_setting(&mut self, d: i32) {
        let Some(s) = self.setting() else { return };
        let before = self.config.clone();
        (s.step)(self, d);
        if self.config != before {
            self.save_config();
        }
    }

    /// A click on a setting: selects it, or steps it when already selected.
    pub(super) fn click_setting(&mut self, i: usize) {
        if self.settings.sel == i {
            self.step_setting(1);
        } else if i < settings().len() {
            self.settings.sel = i;
        }
    }

    pub(super) fn settings_key(&mut self, code: KeyCode) {
        let n = settings().len();
        match code {
            KeyCode::Down | KeyCode::Char('j') => {
                self.settings.sel = (self.settings.sel + 1).min(n.saturating_sub(1))
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.settings.sel = self.settings.sel.saturating_sub(1)
            }
            KeyCode::Right | KeyCode::Char('l' | ' ') | KeyCode::Enter => self.step_setting(1),
            KeyCode::Left | KeyCode::Char('h') => self.step_setting(-1),
            KeyCode::Esc | KeyCode::Char('s') => self.close_settings(),
            KeyCode::Char(c @ '1'..='4') => {
                self.settings.back = None;
                self.open_layout(c);
            }
            KeyCode::Char('S') => {
                self.close_settings();
                self.open_sources();
            }
            KeyCode::Char('/') => self.focus_query(),
            KeyCode::Char('t') => self.toggle_theme(),
            KeyCode::Char('A') => self.cycle_accent(),
            KeyCode::Char('?') => self.modals.push(Modal::Help),
            KeyCode::Char('q') => self.modals.push(Modal::Quit),
            _ => {}
        }
    }
}
