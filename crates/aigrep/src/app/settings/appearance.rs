//! Appearance: theme, accent.

use aigrep_core::config::{Accent, ThemeMode};

use super::{cycle, Setting, Value};

pub(super) const ROWS: &[Setting] = &[
    Setting {
        key: "ui.theme",
        label: "theme",
        desc: "Base palette. Light is tuned for paper-white terminals and Solarized-ish \
               profiles. Same as t.",
        value: |app| Value::choice(app.config.ui.theme.name()),
        step: |app, d| app.config.ui.theme = cycle(ThemeMode::ALL, app.config.ui.theme, d),
    },
    Setting {
        key: "ui.accent",
        label: "accent",
        desc: "Accent hue for selection, matches, bars and the aigrep wordmark. Same as A.",
        value: |app| Value::choice(app.config.ui.accent.name()),
        step: |app, d| app.config.ui.accent = cycle(Accent::ALL, app.config.ui.accent, d),
    },
];
