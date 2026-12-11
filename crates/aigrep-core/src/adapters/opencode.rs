//! opencode (`opc`): the SQLite database `<XDG data>/opencode/opencode*.db` (v1 and v2 tables,
//! read by [`formats::opencode_db`](super::formats::opencode_db)), plus the legacy JSON
//! `storage/` tree of opencode ≤ 1.1, which migrations copied into the database but never
//! deleted. Each copy is kept; the database's wins (higher store priority).
//!
//! See `.scratch/aigrep/research/harness-store-opencode.md`.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::common::{sorted_dirs, sorted_entries, str_at, ParseErrors};
use super::formats::opencode_db::{read_db, v1_session, Head, Target};
use super::{Adapter, AdapterWarning, Sink, StoreFile};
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

    fn discover(&self, env: &Env) -> Vec<StoreFile> {
        let root = data_root(env);
        // `opencode.db`, or `opencode-<channel>.db` for other release channels.
        let mut dbs: Vec<PathBuf> = sorted_entries(&root)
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
        let legacy = sorted_dirs(&root.join("storage/session"))
            .into_iter()
            .flat_map(|project| sorted_entries(&project))
            .filter(|p| p.extension().is_some_and(|e| e == "json") && p.is_file());
        dbs.into_iter()
            .map(|p| StoreFile::sqlite(p, "db"))
            .chain(legacy.map(|p| StoreFile::file(p, "legacy")))
            .collect()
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
                return errors.report(out);
            }
        },
        Err(e) => {
            return out.warning(AdapterWarning::StoreUnreadable {
                path: file.path.clone(),
                why: e.to_string(),
            })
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
    for path in json_files(&storage.join("message").join(&id)) {
        let Some(message) = load(&path, &mut errors) else {
            continue;
        };
        let parts = str_at(&message, "id")
            .map(|mid| json_files(&storage.join("part").join(mid)))
            .unwrap_or_default()
            .iter()
            .filter_map(|p| load(p, &mut errors))
            .collect();
        messages.push((message, parts));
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
    errors.report(out);
}

fn json_files(dir: &Path) -> Vec<PathBuf> {
    sorted_entries(dir)
        .into_iter()
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .collect()
}

fn load(path: &Path, errors: &mut ParseErrors) -> Option<Value> {
    let text = fs::read_to_string(path).ok()?;
    match serde_json::from_str(&text) {
        Ok(v) => Some(v),
        Err(e) => {
            errors.add(|| format!("{}: {e}", name(path)));
            None
        }
    }
}

fn name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
