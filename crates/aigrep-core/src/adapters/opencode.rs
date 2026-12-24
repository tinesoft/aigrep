//! opencode (`opc`): the SQLite database `<XDG data>/opencode/opencode*.db` (v1 and v2 tables,
//! read by [`formats::opencode_db`](super::formats::opencode_db)), plus the legacy JSON
//! `storage/` tree of opencode ≤ 1.1, which migrations copied into the database but never
//! deleted. Each copy is kept; the database's wins (higher store priority).
//!
//! See `.scratch/aigrep/research/harness-store-opencode.md`.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::beside::json_files_or;
use super::common::{entries_beside, json_beside, str_at, ParseErrors, Unread};
use super::formats::opencode_db::{read_db, v1_session, Head, Target};
use super::{Adapter, AdapterWarning, Listing, Lost, Sink, StoreFile};
use crate::model::{AdapterInfo, Family, HarnessId, ResumeSpec, StoreDesc, Support};
use crate::Env;

pub struct OpenCode;

const RESUME: ResumeSpec = ResumeSpec::Command {
    template: "opencode --session {id}",
    from_project: true,
};

static INFO: AdapterInfo = AdapterInfo {
    id: HarnessId::Opc,
    name: "opencode",
    family: Family::Oss,
    support: Support::Full,
    stores: &[
        StoreDesc {
            id: "db",
            label: "~/.local/share/opencode/opencode.db",
            priority: 2,
            resume: RESUME,
        },
        StoreDesc {
            id: "legacy",
            label: "~/.local/share/opencode/storage",
            priority: 1,
            resume: RESUME,
        },
    ],
};

/// `<XDG data home>/opencode`, on every OS.
fn data_root(env: &Env) -> PathBuf {
    env.var("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| env.home().join(".local/share"))
        .join("opencode")
}

impl Adapter for OpenCode {
    fn info(&self) -> &'static AdapterInfo {
        &INFO
    }

    fn discover(&self, env: &Env, listing: &Listing) -> Vec<StoreFile> {
        let root = data_root(env);
        // `opencode.db`, or `opencode-<channel>.db` for other release channels.
        let mut dbs: Vec<PathBuf> = listing
            .entries(&root)
            .into_iter()
            .filter(|p| {
                let name = p.file_name().unwrap_or_default().to_string_lossy();
                name.starts_with("opencode") && name.ends_with(".db") && p.is_file()
            })
            .collect();
        if let Some(db) = env.var("OPENCODE_DB").filter(|v| *v != ":memory:") {
            let db = root.join(db); // an absolute value replaces the root
            if db.is_file() && !dbs.contains(&db) {
                dbs.push(db);
            }
        }
        let legacy = listing
            .dirs(&root.join("storage/session"))
            .into_iter()
            .flat_map(|project| listing.entries(&project))
            .filter(|p| p.extension().is_some_and(|e| e == "json") && p.is_file());
        dbs.into_iter()
            .map(|p| StoreFile::sqlite(p, "db"))
            .chain(legacy.map(|p| StoreFile::file(p, "legacy")))
            .collect()
    }

    fn beside(&self, file: &StoreFile) -> Vec<PathBuf> {
        if file.sqlite {
            return vec![];
        }
        let Some(storage) = file.path.ancestors().nth(3) else {
            return vec![];
        };
        // A session file is named after its id, and a message file too.
        let id = |path: &Path| path.file_stem().unwrap_or_default().to_os_string();
        let messages = json_files_or(&storage.join("message").join(id(&file.path)));
        let parts = messages
            .iter()
            .filter(|m| m.extension().is_some())
            .flat_map(|m| json_files_or(&storage.join("part").join(id(m))));
        parts.chain(messages.iter().cloned()).collect()
    }

    fn read(&self, file: &StoreFile, _env: &Env, out: &mut dyn Sink) {
        if file.sqlite {
            read_db(file, HarnessId::Opc, out);
        } else {
            read_legacy(file, out);
        }
    }
}

/// A legacy session: `storage/session/<project>/<id>.json`, its messages in
/// `storage/message/<id>/` and each message's parts in `storage/part/<message>/`.
fn read_legacy(file: &StoreFile, out: &mut dyn Sink) {
    let mut errors = ParseErrors::default();
    let info = match fs::read_to_string(&file.path) {
        Ok(text) => match serde_json::from_str::<Value>(&text) {
            Ok(v) => v,
            Err(e) => {
                errors.add(|| format!("{}: {e}", name(&file.path)));
                return errors.report(Lost::Unknown, out);
            }
        },
        Err(e) => {
            return out.warning(
                AdapterWarning::StoreUnreadable {
                    path: file.path.clone(),
                    why: e.to_string(),
                },
                Lost::Unknown,
            )
        }
    };
    let Some(storage) = file.path.ancestors().nth(3) else {
        return;
    };
    let id = str_at(&info, "id").map(str::to_owned).unwrap_or_else(|| {
        let stem = file.path.file_stem().unwrap_or_default();
        stem.to_string_lossy().into_owned()
    });
    let mut messages: Vec<(Value, Vec<Value>)> = vec![];
    // Each message with its parts, unless one of the files can't be read.
    let mut read_messages = || -> Result<(), Unread> {
        for message in json_files(&storage.join("message").join(&id), &mut errors, out)? {
            let parts = match str_at(&message, "id") {
                Some(mid) => json_files(&storage.join("part").join(mid), &mut errors, out)?,
                None => vec![],
            };
            messages.push((message, parts));
        }
        Ok(())
    };
    if read_messages().is_err() {
        return;
    }
    let created = |m: &Value| {
        m.get("time")
            .and_then(|t| t.get("created"))
            .and_then(Value::as_i64)
    };
    messages.sort_by(|a, b| {
        (created(&a.0), str_at(&a.0, "id")).cmp(&(created(&b.0), str_at(&b.0, "id")))
    });
    let time = |k: &str| {
        info.get("time")
            .and_then(|t| t.get(k))
            .and_then(Value::as_i64)
    };
    let head = Head {
        id,
        parent: str_at(&info, "parentID").map(str::to_owned),
        project: str_at(&info, "directory").map(str::to_owned),
        title: str_at(&info, "title").map(str::to_owned),
        created: time("created"),
        updated: time("updated"),
        model: None,
    };
    let target = Target {
        harness: HarnessId::Opc,
        store: file.store,
        source_path: &file.path,
    };
    out.session(v1_session(head, messages, &target));
    errors.report(Lost::Nothing, out);
}

/// Every JSON file in `dir`, parsed.
fn json_files(
    dir: &Path,
    errors: &mut ParseErrors,
    out: &mut dyn Sink,
) -> Result<Vec<Value>, Unread> {
    let mut found = vec![];
    for path in entries_beside(dir, out)? {
        if path.extension().is_some_and(|e| e == "json") {
            found.extend(json_beside(&path, errors, out)?);
        }
    }
    Ok(found)
}

fn name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
