//! The command palette (`:` or `` ` ``): every screen-level command by name, filtered as you
//! type, run with `enter` or a click (the prototype's `paletteCmds`).

use ratatui::crossterm::event::KeyCode;

use super::{App, Control, Modal, Screen};

/// What a palette row does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteCommand {
    Search,
    Home,
    Layout(char),
    Transcript,
    Sources,
    Settings,
    Cleanup,
    Grouping,
    Sort,
    Mode,
    Theme,
    Accent,
    Splash,
    Help,
    Quit,
}

/// Every command, in the order the palette lists them: label, key hint, command.
const COMMANDS: [(&str, &str, PaletteCommand); 18] = [
    ("Search", "/", PaletteCommand::Search),
    ("Go to start screen", "H", PaletteCommand::Home),
    ("Layout: Results", "1", PaletteCommand::Layout('1')),
    ("Layout: Split", "2", PaletteCommand::Layout('2')),
    ("Layout: Tree", "3", PaletteCommand::Layout('3')),
    ("Layout: Timeline", "4", PaletteCommand::Layout('4')),
    ("Open transcript", "v", PaletteCommand::Transcript),
    ("Open Sources", "S", PaletteCommand::Sources),
    ("Open Settings", "s", PaletteCommand::Settings),
    ("Clean up removed sessions", "", PaletteCommand::Cleanup),
    ("Cycle grouping", "g", PaletteCommand::Grouping),
    ("Cycle sort order", "o", PaletteCommand::Sort),
    ("Cycle match mode", "tab", PaletteCommand::Mode),
    ("Toggle theme (dark / light)", "t", PaletteCommand::Theme),
    ("Cycle accent", "A", PaletteCommand::Accent),
    ("Replay indexing splash", "ctrl-r", PaletteCommand::Splash),
    ("Help", "?", PaletteCommand::Help),
    ("Quit", "q", PaletteCommand::Quit),
];

/// The palette's filter and selected row (an index into [`App::palette_commands`]).
#[derive(Debug, Default)]
pub struct PaletteState {
    pub query: String,
    pub sel: usize,
}

impl App {
    pub(super) fn open_palette(&mut self) {
        self.palette = PaletteState::default();
        self.modals.push(Modal::Palette);
    }

    pub fn palette_state(&self) -> &PaletteState {
        &self.palette
    }

    /// The commands whose label contains the filter, case ignored.
    pub fn palette_commands(&self) -> Vec<(&'static str, &'static str, PaletteCommand)> {
        let q = self.palette.query.to_lowercase();
        COMMANDS
            .into_iter()
            .filter(|(label, _, _)| label.to_lowercase().contains(&q))
            .collect()
    }

    pub(super) fn clear_palette_filter(&mut self) {
        self.palette.query.clear();
        self.palette.sel = 0;
    }

    pub(super) fn palette_key(&mut self, code: KeyCode) -> Control {
        let n = self.palette_commands().len();
        let sel = self.palette.sel.min(n.saturating_sub(1));
        match code {
            KeyCode::Down => self.palette.sel = (sel + 1).min(n.saturating_sub(1)),
            KeyCode::Up => self.palette.sel = sel.saturating_sub(1),
            KeyCode::Enter => return self.run_palette_row(sel),
            KeyCode::Backspace => {
                self.palette.query.pop();
                self.palette.sel = 0;
            }
            KeyCode::Char(':') if self.palette.query.is_empty() => {
                self.modals.pop();
            }
            KeyCode::Char(c) => {
                self.palette.query.push(c);
                self.palette.sel = 0;
            }
            _ => {}
        }
        Control::Continue
    }

    /// Runs the `i`th listed command (a click or `enter`).
    pub(super) fn run_palette_row(&mut self, i: usize) -> Control {
        let Some((_, _, cmd)) = self.palette_commands().get(i).copied() else {
            return Control::Continue;
        };
        self.modals.retain(|m| *m != Modal::Palette);
        self.run_command(cmd);
        Control::Continue
    }

    fn run_command(&mut self, cmd: PaletteCommand) {
        let start = self.screen == Screen::Start;
        match cmd {
            PaletteCommand::Search => self.focus_query(),
            PaletteCommand::Home => self.go_home(),
            PaletteCommand::Layout(c) if start => self.browse(c),
            PaletteCommand::Layout(c) => self.open_layout(c),
            PaletteCommand::Transcript => self.open_reader(),
            PaletteCommand::Sources if start => self.browse('S'),
            PaletteCommand::Sources => self.open_sources(),
            PaletteCommand::Settings => self.open_settings(),
            PaletteCommand::Cleanup => self.open_cleanup(false),
            PaletteCommand::Grouping => self.cycle_grouping(),
            PaletteCommand::Sort => self.cycle_sort(),
            PaletteCommand::Mode => self.cycle_mode(),
            PaletteCommand::Theme => self.toggle_theme(),
            PaletteCommand::Accent => self.cycle_accent(),
            PaletteCommand::Splash => self.replay_splash(),
            PaletteCommand::Help => self.modals.push(Modal::Help),
            PaletteCommand::Quit => self.modals.push(Modal::Quit),
        }
    }
}
