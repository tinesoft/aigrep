//! Search: case.

use aigrep_core::config::Case;

use super::{cycle, Setting, Value};

pub(super) const ROWS: &[Setting] = &[Setting {
    key: "search.case",
    label: "case",
    desc: "Smart: case-insensitive unless the query has a capital letter.",
    value: |app| Value::choice(app.config.search.case.name()),
    step: |app, d| {
        app.config.search.case = cycle(Case::ALL, app.config.search.case, d);
        app.run();
    },
}];
