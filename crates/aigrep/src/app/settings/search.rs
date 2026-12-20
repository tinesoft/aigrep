//! Search: match mode, case, default date range, sessions per group.

use aigrep_core::config::{After, Case, PerGroup};

use super::{cycle, Setting, Value};

/// The row's words for each `after` (the file holds `any`, `90d`, …).
fn after_label(v: After) -> &'static str {
    match v {
        After::Any => "any time",
        After::Days90 => "90 days",
        After::Days30 => "30 days",
        After::Days7 => "7 days",
    }
}

pub(super) const ROWS: &[Setting] = &[
    Setting {
        key: Some("search.mode"),
        label: "match mode",
        desc: "Mode a new query starts in. tab cycles literal → regex → fuzzy → semantic. \
               Semantic is offered once enabled; while it is off, a saved semantic starts in \
               literal.",
        value: |app| Value::choice(app.config.search.mode.name()),
        step: |app, d| {
            app.config.search.mode = cycle(app.modes(), app.config.search.mode, d);
            app.set_mode(app.config.search.mode);
        },
    },
    Setting {
        key: Some("search.case"),
        label: "case",
        desc: "Smart: case-insensitive unless the query has a capital letter.",
        value: |app| Value::choice(app.config.search.case.name()),
        step: |app, d| {
            app.config.search.case = cycle(Case::ALL, app.config.search.case, d);
            app.run();
        },
    },
    Setting {
        key: Some("search.after"),
        label: "default date range",
        desc: "Adds an after: facet to every new query. Facets you type always win.",
        value: |app| Value::choice(after_label(app.config.search.after)),
        step: |app, d| {
            app.config.search.after = cycle(After::ALL, app.config.search.after, d);
            app.run();
        },
    },
    Setting {
        key: Some("search.per_group"),
        label: "sessions per group",
        desc: "How many sessions each Results group shows before \"… more sessions\". l loads \
               that many more.",
        value: |app| Value::choice(app.config.search.per_group.count().to_string()),
        step: |app, d| {
            app.config.search.per_group = cycle(PerGroup::ALL, app.config.search.per_group, d)
        },
    },
];
