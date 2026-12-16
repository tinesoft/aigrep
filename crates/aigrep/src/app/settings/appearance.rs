//! Appearance: theme, accent, and the defaults a run starts with (open on, results layout,
//! group results by, sort sessions by).

use aigrep_core::config::{Accent, Layout, OpenOn, ThemeMode};
use aigrep_core::{Grouping, Sort};

use super::{cycle, Setting, Value};

pub(super) const ROWS: &[Setting] = &[
    Setting {
        key: Some("ui.theme"),
        label: "theme",
        desc: "Base palette. Light is tuned for paper-white terminals and Solarized-ish \
               profiles. Same as t.",
        value: |app| Value::choice(app.config.ui.theme.name()),
        step: |app, d| app.config.ui.theme = cycle(ThemeMode::ALL, app.config.ui.theme, d),
    },
    Setting {
        key: Some("ui.accent"),
        label: "accent",
        desc: "Accent hue for selection, matches, bars and the aigrep wordmark. Same as A.",
        value: |app| Value::choice(app.config.ui.accent.name()),
        step: |app, d| app.config.ui.accent = cycle(Accent::ALL, app.config.ui.accent, d),
    },
    Setting {
        key: Some("ui.open_on"),
        label: "open on",
        desc: "What aigrep shows when launched without a query: the big search box, or straight \
               into the last layout with your previous query.",
        value: |app| {
            Value::choice(match app.config.ui.open_on {
                OpenOn::Start => "start screen",
                OpenOn::Last => "last layout",
            })
        },
        step: |app, d| app.config.ui.open_on = cycle(OpenOn::ALL, app.config.ui.open_on, d),
    },
    Setting {
        key: Some("ui.layout"),
        label: "results layout",
        desc: "Layout used after a search. 1–4 still switch at any time.",
        value: |app| Value::choice(app.config.ui.layout.name()),
        step: |app, d| {
            app.config.ui.layout = cycle(Layout::ALL, app.config.ui.layout, d);
            app.follow_default_layout();
        },
    },
    Setting {
        key: Some("ui.group_by"),
        label: "group results by",
        desc: "Default grouping for the Results layout. g cycles it for the current session.",
        value: |app| Value::choice(app.config.ui.group_by.name()),
        step: |app, d| {
            app.config.ui.group_by = cycle(Grouping::ALL, app.config.ui.group_by, d);
            app.set_grouping(app.config.ui.group_by);
        },
    },
    Setting {
        key: Some("ui.sort"),
        label: "sort sessions by",
        desc: "Default order of sessions inside each group. o cycles it for the current \
               session.",
        value: |app| Value::choice(app.config.ui.sort.name()),
        step: |app, d| {
            app.config.ui.sort = cycle(Sort::ALL, app.config.ui.sort, d);
            app.sort = app.config.ui.sort;
            app.run();
        },
    },
];
