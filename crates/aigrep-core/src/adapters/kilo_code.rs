//! Kilo Code (`kil`): two eras.
//!
//! - `db`: the current store, `<XDG data>/kilo/kilo.db` (every client writes it), an opencode
//!   fork read by [`formats::opencode_db`](super::formats::opencode_db). Resumable.
//! - `legacy`: the archived Cline/Roo-fork extension's tasks in each editor's
//!   `globalStorage/kilocode.kilo-code/tasks`, read by
//!   [`formats::cline_tasks`](super::formats::cline_tasks). No current client opens them.
//!
//! See `.scratch/aigrep/research/harness-store-kilo-code.md`.

use std::path::PathBuf;

use super::formats::cline_tasks::{beside_task, discover_tasks, editor_user_dirs, read_task};
use super::formats::opencode_db::read_db;
use super::{Adapter, Listing, Sink, StoreFile};
use crate::model::{AdapterInfo, Family, HarnessId, ResumeSpec, StoreDesc, Support};
use crate::Env;

pub struct KiloCode;

static INFO: AdapterInfo = AdapterInfo {
    id: HarnessId::Kil,
    name: "Kilo Code",
    family: Family::Oss,
    support: Support::Full,
    stores: &[
        StoreDesc {
            id: "db",
            label: "~/.local/share/kilo/kilo.db",
            priority: 2,
            resume: ResumeSpec::Command {
                template: "kilo -s {id}",
                from_project: true,
            },
        },
        StoreDesc {
            id: "legacy",
            label: "editor globalStorage/kilocode.kilo-code",
            priority: 1,
            resume: ResumeSpec::Unavailable {
                reason: "legacy Kilo Code task · no current client can open it",
            },
        },
    ],
};

/// `<XDG data home>/kilo`, on every OS (xdg-basedir does no OS branching).
fn data_root(env: &Env) -> PathBuf {
    env.var("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| env.home().join(".local/share"))
        .join("kilo")
}

impl Adapter for KiloCode {
    fn info(&self) -> &'static AdapterInfo {
        &INFO
    }

    fn discover(&self, env: &Env, listing: &Listing) -> Vec<StoreFile> {
        let root = data_root(env);
        // `kilo.db`, `kilo-<channel>.db`, or a dev channel's `opencode-<channel>.db`.
        let mut dbs: Vec<PathBuf> = listing
            .entries(&root)
            .into_iter()
            .filter(|p| {
                let name = p.file_name().unwrap_or_default().to_string_lossy();
                (name.starts_with("kilo") || name.starts_with("opencode-"))
                    && name.ends_with(".db")
                    && p.is_file()
            })
            .collect();
        if let Some(db) = env.var("KILO_DB").filter(|v| *v != ":memory:") {
            let db = root.join(db); // an absolute value replaces the root
            if db.is_file() && !dbs.contains(&db) {
                dbs.push(db);
            }
        }
        let legacy = editor_user_dirs(env).into_iter().flat_map(|user| {
            discover_tasks(
                listing,
                &user.join("globalStorage/kilocode.kilo-code"),
                "legacy",
            )
        });
        dbs.into_iter()
            .map(|p| StoreFile::sqlite(p, "db"))
            .chain(legacy)
            .collect()
    }

    fn beside(&self, file: &StoreFile) -> Vec<PathBuf> {
        if file.sqlite {
            vec![]
        } else {
            beside_task(file)
        }
    }

    fn read(&self, file: &StoreFile, _env: &Env, out: &mut dyn Sink) {
        if file.sqlite {
            read_db(file, HarnessId::Kil, out);
        } else {
            read_task(file, HarnessId::Kil, out);
        }
    }
}
