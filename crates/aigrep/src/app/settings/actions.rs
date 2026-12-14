//! Actions: what `enter` does.

use aigrep_core::config::OnEnter;

use super::{cycle, Setting, Value};

/// The row's words for each `on_enter` (the file holds `cd`, `copy`, `print`).
fn on_enter_label(v: OnEnter) -> &'static str {
    match v {
        OnEnter::Cd => "cd on exit",
        OnEnter::Copy => "copy path",
        OnEnter::Print => "print path",
    }
}

pub(super) const ROWS: &[Setting] = &[Setting {
    key: "actions.on_enter",
    label: "enter does",
    desc: "cd on exit needs the shell hook. copy path and print path work without it.",
    value: |app| Value::choice(on_enter_label(app.config.actions.on_enter)),
    step: |app, d| {
        app.config.actions.on_enter = cycle(OnEnter::ALL, app.config.actions.on_enter, d)
    },
}];
