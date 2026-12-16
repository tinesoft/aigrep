//! Actions: editor, new pane, what `enter` does, shell hook.

use aigrep_core::config::{OnEnter, Pane};

use super::{cycle, Setting, Tone, Value};
use crate::app::{App, Modal, ToastKind};

/// The row's words for each `on_enter` (the file holds `cd`, `copy`, `print`).
fn on_enter_label(v: OnEnter) -> &'static str {
    match v {
        OnEnter::Cd => "cd on exit",
        OnEnter::Copy => "copy path",
        OnEnter::Print => "print path",
    }
}

/// The editor row's choices; `$EDITOR` leaves the `editor` key unset.
const EDITORS: [&str; 5] = ["$EDITOR", "code", "zed", "nvim", "cursor"];

pub(super) const ROWS: &[Setting] = &[
    Setting {
        key: Some("editor"),
        label: "editor (e)",
        desc: "Command used to open a project folder.",
        value: |app| Value::choice(app.config.editor().unwrap_or(EDITORS[0])),
        step: |app, d| {
            let mut all: Vec<String> = EDITORS.iter().map(|e| e.to_string()).collect();
            all.extend(app.settings.custom_editor.clone());
            let cur = app.config.editor().unwrap_or(EDITORS[0]);
            let i = all.iter().position(|e| e == cur).unwrap_or(0) as i32;
            let next = &all[(i + d).rem_euclid(all.len() as i32) as usize];
            app.config.editor = (next != EDITORS[0]).then(|| next.clone());
        },
    },
    Setting {
        key: Some("actions.pane"),
        label: "new pane (w)",
        desc: "Where w and \"resume in a new pane\" open. Auto tries tmux, then zellij, Windows \
               Terminal and WezTerm. Off turns w off.",
        value: |app| Value::choice(app.config.actions.pane.name().replace('-', " ")),
        step: |app, d| app.config.actions.pane = cycle(Pane::ALL, app.config.actions.pane, d),
    },
    Setting {
        key: Some("actions.on_enter"),
        label: "enter does",
        desc: "cd on exit needs the shell hook. copy path and print path work without it.",
        value: |app| Value::choice(on_enter_label(app.config.actions.on_enter)),
        step: |app, d| {
            app.config.actions.on_enter = cycle(OnEnter::ALL, app.config.actions.on_enter, d)
        },
    },
    Setting {
        key: None,
        label: "shell hook",
        desc: "Lets enter cd into a project after aigrep exits. Added once with aigrep init.",
        value: |app| {
            if app.opts.hook.cd_file.is_some() {
                Value {
                    text: "active".into(),
                    tone: Tone::On,
                }
            } else if app.hook_in_rc() {
                Value::choice("in rc · restart shell")
            } else {
                Value::choice("not installed")
            }
        },
        step: |app, _| {
            if app.opts.hook.cd_file.is_some() {
                app.show_toast("shell hook is active", ToastKind::Info);
            } else {
                app.exit.picked = None;
                app.exit.tab = 0;
                app.modals.push(Modal::Hook);
            }
        },
    },
];

/// Remembers a custom `editor` (not one of the row's choices) when Settings opens, so stepping
/// away from it can come back.
pub(super) fn remember_custom_editor(app: &mut App) {
    if let Some(e) = app.config.editor() {
        if !EDITORS.contains(&e) {
            app.settings.custom_editor = Some(e.to_string());
        }
    }
}
