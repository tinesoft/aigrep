//! VS Code-family storage, shared by Copilot VS Code (`cpv`) and Cursor (`cur`): the user data
//! dirs, `workspace.json` folder links, URIs, and `state.vscdb` databases read through a cached
//! snapshot copy.
//!
//! See `.scratch/aigrep/research/harness-store-copilot-vscode.md` and `harness-store-cursor.md`.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rusqlite::types::ValueRef;
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde_json::Value;

use crate::adapters::common::{percent_decode, stamp, str_at, StampCache};
use crate::adapters::snapshot::{sidecar, Snapshot};
use crate::adapters::{AdapterWarning, Lost, Sink};
use crate::Env;

/// Every existing `<app data>/<product>/User` dir, products in the given order. All three OS
/// layouts are checked on every OS (only existing dirs count), so a fake home holding any of them
/// is found: macOS `~/Library/Application Support`, Linux `$XDG_CONFIG_HOME|~/.config`, Windows
/// `%APPDATA%|~/AppData/Roaming`, plus VS Code's `VSCODE_APPDATA` override.
pub(in crate::adapters) fn user_dirs(env: &Env, products: &[&str]) -> Vec<PathBuf> {
    let home = env.home();
    let bases: Vec<PathBuf> = [
        env.var("VSCODE_APPDATA").map(PathBuf::from),
        Some(
            env.var("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join(".config")),
        ),
        Some(home.join("Library/Application Support")),
        Some(
            env.var("APPDATA")
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join("AppData/Roaming")),
        ),
    ]
    .into_iter()
    .flatten()
    .collect();
    let mut out: Vec<PathBuf> = vec![];
    for product in products {
        for base in &bases {
            let dir = base.join(product).join("User");
            if dir.is_dir() && !out.contains(&dir) {
                out.push(dir);
            }
        }
    }
    out
}

/// The project folder a `workspaceStorage/<id>/workspace.json` links to: its `folder`, or the
/// directory of its `.code-workspace` file.
pub(in crate::adapters) fn workspace_folder(ws_dir: &Path) -> Option<PathBuf> {
    let text = fs::read_to_string(ws_dir.join("workspace.json")).ok()?;
    let v: Value = serde_json::from_str(&text).ok()?;
    if let Some(folder) = str_at(&v, "folder") {
        return uri_path(folder);
    }
    let file = uri_path(str_at(&v, "workspace")?)?;
    file.parent().map(Path::to_path_buf)
}

/// The path of a URI: a string (`file:///…`, `vscode-remote://wsl%2BUbuntu/…`), a serialized
/// `UriComponents` object, or a plain path. Remote URIs give the path on the remote machine;
/// Windows drive paths lose their leading slash (`/c:/Users` → `c:/Users`).
pub(in crate::adapters) fn uri_path(uri: impl UriLike) -> Option<PathBuf> {
    let raw = uri.raw_path()?;
    let path = percent_decode(&raw);
    let b = path.as_bytes();
    let path = if b.len() >= 3 && b[0] == b'/' && b[1].is_ascii_alphabetic() && b[2] == b':' {
        path[1..].to_owned()
    } else {
        path
    };
    (!path.is_empty()).then(|| PathBuf::from(path))
}

pub(in crate::adapters) trait UriLike {
    fn raw_path(&self) -> Option<String>;
}

impl UriLike for &str {
    fn raw_path(&self) -> Option<String> {
        let Some((_, rest)) = self.split_once("://") else {
            return Some((*self).to_owned());
        };
        // Skip the authority; drop any query or fragment.
        let path = rest.find('/').map_or("", |i| &rest[i..]);
        let end = path.find(['?', '#']).unwrap_or(path.len());
        Some(path[..end].to_owned())
    }
}

impl UriLike for &Value {
    fn raw_path(&self) -> Option<String> {
        match self {
            Value::String(s) => s.as_str().raw_path(),
            Value::Object(_) => {
                // `{uri, range}` locations wrap the URI.
                if let Some(inner) = self.get("uri") {
                    return inner.raw_path();
                }
                str_at(self, "path")
                    .or_else(|| str_at(self, "fsPath"))
                    .map(str::to_owned)
            }
            _ => None,
        }
    }
}

/// One `ItemTable` value of a `state.vscdb`, as JSON.
pub(in crate::adapters) fn item(conn: &Connection, key: &str) -> rusqlite::Result<Option<Value>> {
    let text: Option<String> = conn
        .query_row("SELECT value FROM ItemTable WHERE key = ?1", [key], |r| {
            Ok(text_of(r.get_ref(0)?))
        })
        .optional()?
        .flatten();
    Ok(text.and_then(|t| serde_json::from_str(&t).ok()))
}

/// A TEXT or BLOB column as text.
pub(in crate::adapters) fn text_of(v: ValueRef<'_>) -> Option<String> {
    match v {
        ValueRef::Text(t) | ValueRef::Blob(t) => Some(String::from_utf8_lossy(t).into_owned()),
        _ => None,
    }
}

const CACHED_DBS: usize = 256;

/// What an adapter loaded from auxiliary databases (`state.vscdb`), by path. A rescan reads many
/// session files against the same few databases, which can be large (Cursor's reach gigabytes),
/// so each one is snapshot-copied and loaded once per change (of the db or its `-wal`), not once
/// per session file.
pub(in crate::adapters) struct DbCache<T>(StampCache<T>);

impl<T> DbCache<T> {
    pub(in crate::adapters) const fn new() -> Self {
        DbCache(StampCache::new(CACHED_DBS))
    }

    /// `load` run on a snapshot copy of `db`, or the cached result while `db` is unchanged.
    /// `None` when `db` doesn't exist or can't be read (reported once, as a warning).
    pub(in crate::adapters) fn get(
        &self,
        db: &Path,
        env: &Env,
        out: &mut dyn Sink,
        load: impl FnOnce(&Connection) -> rusqlite::Result<T>,
    ) -> Option<Arc<T>> {
        let stamp = stamp(db, Some(&sidecar(db, "-wal")))?;
        self.0.get(db, stamp, || {
            read_snapshot(db, env, load)
                .map_err(|why| {
                    out.warning(
                        AdapterWarning::StoreUnreadable {
                            path: db.to_path_buf(),
                            why,
                        },
                        Lost::Nothing,
                    )
                })
                .ok()
        })
    }
}

fn read_snapshot<T>(
    db: &Path,
    env: &Env,
    load: impl FnOnce(&Connection) -> rusqlite::Result<T>,
) -> Result<T, String> {
    let snap = Snapshot::take(db, &env.index_dir().join("snapshots"))
        .map_err(|e| format!("snapshot copy failed: {e}"))?;
    // Our own copy: opening it read-write lets SQLite replay its WAL.
    let conn = Connection::open_with_flags(snap.db(), OpenFlags::SQLITE_OPEN_READ_WRITE)
        .map_err(|e| e.to_string())?;
    let out = load(&conn).map_err(|e| e.to_string());
    drop(conn);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uri_paths() {
        let p = |s: &str| uri_path(s).map(|p| p.to_string_lossy().into_owned());
        assert_eq!(
            p("file:///home/u/my%20app").as_deref(),
            Some("/home/u/my app")
        );
        assert_eq!(
            p("file:///c%3A/Users/u/app").as_deref(),
            Some("c:/Users/u/app")
        );
        assert_eq!(
            p("vscode-remote://wsl%2BUbuntu/home/u/api").as_deref(),
            Some("/home/u/api")
        );
        assert_eq!(p("/plain/path").as_deref(), Some("/plain/path"));
        let obj = serde_json::json!({"$mid": 1, "scheme": "file", "path": "/d:/code"});
        assert_eq!(uri_path(&obj), Some(PathBuf::from("d:/code")));
    }
}
