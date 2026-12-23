//! Index: watch stores live, include subagent sessions, removed sessions, index location, semantic search,
//! harness sources.

use aigrep_core::config::{IndexLocation, Removed};
use aigrep_core::format::bytes;

use super::{cycle, Setting, Tone, Value};
use crate::app::{App, ToastKind};
use crate::ui::text::coverage_pct;

/// The toast for a changed index location.
const MOVES: &str = "index moves at next launch";

pub(super) const ROWS: &[Setting] = &[
    Setting {
        key: Some("index.watch"),
        label: "watch stores live",
        desc: "Re-index as harnesses write new sessions. Off: aigrep rescans on every launch instead.",
        value: |app| Value::flag(app.config.index.watch),
        step: |app, _| {
            app.config.index.watch ^= true;
            app.follow_stores(app.config.index.watch);
        },
    },
    Setting {
        key: Some("index.subagents"),
        label: "include subagent sessions",
        desc: "Show sessions a harness starts on its own inside another session. They stay in the index and resume through their parent.",
        value: |app| Value::flag(app.config.index.subagents),
        step: |app, _| {
            app.config.index.subagents ^= true;
            app.run();
        },
    },
    Setting {
        key: Some("index.removed"),
        label: "removed sessions",
        desc: "Sessions their harness no longer keeps. keep: they stay searchable and readable, \
               marked ⊘, but can't be resumed or revealed. delete: each rescan drops them. \
               Switching to delete asks first.",
        value: |app| Value::choice(app.config.index.removed.name()),
        step: |app, d| app.choose_removed(cycle(Removed::ALL, app.config.index.removed, d)),
    },
    Setting {
        key: Some("index.location"),
        label: "index location",
        desc: "Where the search index lives: the platform data dir (~/.local/share/aigrep on \
               Linux) or cache dir (~/.cache/aigrep), to keep it out of backups. Applies at the \
               next launch; AIGREP_HOME overrides it. Transcripts are never copied.",
        value: |app| {
            if app.index_home_set() {
                return Value {
                    text: "set by AIGREP_HOME".into(),
                    tone: Tone::Off,
                };
            }
            Value::choice(match app.config.index.location {
                IndexLocation::Data => "data dir",
                IndexLocation::Cache => "cache dir",
            })
        },
        step: |app, d| {
            if app.index_home_set() {
                app.show_toast("AIGREP_HOME sets the index location", ToastKind::Info);
                return;
            }
            app.config.index.location = cycle(IndexLocation::ALL, app.config.index.location, d);
            if app.config.index.location != app.core.env().index_location() {
                app.show_toast(MOVES, ToastKind::Info);
            } else if app.toast.as_ref().is_some_and(|t| t.text == MOVES) {
                // Back to the index in use: nothing moves.
                app.toast = None;
            }
        },
    },
    Setting {
        key: None,
        label: "semantic search",
        desc: "Matches messages by meaning. Turn it on with aigrep index --semantic (english, \
               46 MB; --semantic-model multilingual, 250 MB) and off with --no-semantic. Shows \
               the model, coverage and disk space.",
        value: |app| match app.semantic() {
            None => Value {
                text: "off · aigrep index --semantic".into(),
                tone: Tone::Off,
            },
            Some(s) if s.is_catching_up() => Value::choice(format!(
                "{} · {}% covered",
                s.model,
                coverage_pct(s)
            )),
            Some(s) => Value {
                text: format!("{} · {}", s.model, bytes(s.bytes)),
                tone: Tone::On,
            },
        },
        step: |app, _| {
            app.show_toast(
                "aigrep turns this on and off from the command line",
                ToastKind::Info,
            )
        },
    },
    Setting {
        key: None,
        label: "harness sources",
        desc: "Which harness stores are found, their paths and adapter warnings. Opens the \
               Sources screen.",
        value: |_| Value::choice("open  S"),
        step: |app, _| {
            app.close_settings();
            app.open_sources();
        },
    },
];

impl App {
    /// `AIGREP_HOME` is set: it decides where the index lives.
    fn index_home_set(&self) -> bool {
        self.core.env().aigrep_home().is_some()
    }
}
