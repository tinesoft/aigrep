//! Privacy: redact secrets in previews, allow R to reveal, remember searches.

use super::{Setting, Value};
use crate::app::{Modal, ToastKind};

pub(super) const ROWS: &[Setting] = &[
    Setting {
        key: Some("privacy.redact"),
        label: "redact secrets in previews",
        desc: "API keys, tokens and passwords show as sk-…████. Off shows them in the Reader, \
               after a confirmation. Result previews stay redacted: the index never stores \
               secrets.",
        value: |app| Value::flag_warn(app.config.privacy.redact),
        // Off asks first, in the modal `R` uses (`App::reveal_confirm` turns it off), and only
        // while reveal is allowed.
        step: |app, _| {
            if app.config.privacy.redact && !app.config.privacy.allow_reveal {
                app.show_toast("reveal is off in Settings", ToastKind::Info);
            } else if app.config.privacy.redact {
                app.modals.push(Modal::Reveal);
            } else {
                app.config.privacy.redact = true;
                app.reload_reader();
            }
        },
    },
    Setting {
        key: Some("privacy.allow_reveal"),
        label: "allow R to reveal",
        desc: "Lets R show one redacted value after a confirmation. Off: secrets stay hidden \
               in the reader too.",
        value: |app| Value::flag(app.config.privacy.allow_reveal),
        step: |app, _| {
            app.config.privacy.allow_reveal ^= true;
            app.reload_reader();
        },
    },
    Setting {
        key: Some("privacy.history"),
        label: "remember searches",
        desc: "Keep recent searches for the start screen. Stored in config.toml, never synced. \
               Saved searches are kept either way.",
        value: |app| Value::flag(app.config.privacy.history),
        step: |app, _| app.config.privacy.history ^= true,
    },
];
