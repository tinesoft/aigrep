//! A made-up harness over plain text files, for tests that change its stores between rescans.

use std::fs;
use std::path::PathBuf;

use aigrep_core::adapters::{Adapter, AdapterWarning, Sink, StoreFile};
use aigrep_core::{
    AdapterInfo, Aigrep, Env, Family, HarnessId, Message, Query, ResumeSpec, Role, Session,
    SessionKey, SessionKind, StoreDesc, Support,
};
use chrono::{TimeZone, Utc};

use super::Fixture;

/// A two-store harness over plain text files: `<home>/fake/{new,old}/*.txt`, one `id<TAB>text`
/// message per line. The `new` store wins over `old` for a session kept in both. A session whose
/// id starts with `sub-` is a subagent session; a file that can't be read leaves a warning, as
/// the real adapters do.
pub struct Lines;

static LINES_INFO: AdapterInfo = AdapterInfo {
    id: HarnessId::Aid,
    name: "Lines",
    family: Family::Oss,
    support: Support::Experimental,
    stores: &[
        StoreDesc {
            id: "new",
            label: "fake/new",
            priority: 2,
            resume: ResumeSpec::Unavailable { reason: "test" },
        },
        StoreDesc {
            id: "old",
            label: "fake/old",
            priority: 1,
            resume: ResumeSpec::Unavailable { reason: "test" },
        },
    ],
};

impl Adapter for Lines {
    fn info(&self) -> &'static AdapterInfo {
        &LINES_INFO
    }

    fn discover(&self, env: &Env) -> Vec<StoreFile> {
        let mut out = vec![];
        for store in ["new", "old"] {
            let mut paths: Vec<PathBuf> = fs::read_dir(env.home().join("fake").join(store))
                .map(|rd| rd.map(|e| e.unwrap().path()).collect())
                .unwrap_or_default();
            paths.sort();
            out.extend(paths.into_iter().map(|path| StoreFile::file(path, store)));
        }
        out
    }

    fn read(&self, file: &StoreFile, _env: &Env, out: &mut dyn Sink) {
        let text = match fs::read_to_string(&file.path) {
            Ok(text) => text,
            Err(e) => {
                return out.warning(AdapterWarning::StoreUnreadable {
                    path: file.path.clone(),
                    why: e.to_string(),
                })
            }
        };
        let mut sessions: Vec<Session> = vec![];
        for line in text.lines() {
            let (id, text) = line.split_once('\t').unwrap();
            if !sessions.iter().any(|s| s.key.id == id) {
                sessions.push(session(id, file));
            }
            let s = sessions.iter_mut().find(|s| s.key.id == id).unwrap();
            s.messages.push(Message {
                idx: s.messages.len() as u32,
                role: Role::User,
                ts: None,
                model: None,
                text: text.to_string(),
                lang: None,
                files: vec![],
            });
        }
        for s in sessions {
            out.session(s);
        }
    }
}

fn session(id: &str, file: &StoreFile) -> Session {
    let at = Utc.with_ymd_and_hms(2026, 11, 1, 12, 0, 0).unwrap();
    Session {
        key: SessionKey {
            harness: HarnessId::Aid,
            id: id.to_string(),
        },
        synthetic_id: false,
        store: file.store,
        source_path: file.path.clone(),
        project: None,
        title: None,
        branch: None,
        models: vec![],
        started: at,
        updated: at,
        kind: if id.starts_with("sub-") {
            SessionKind::Subagent
        } else {
            SessionKind::Main
        },
        parent: None,
        forked_from: None,
        imported_from: None,
        resume_off: None,
        messages: vec![],
    }
}

static LINES: &[&dyn Adapter] = &[&Lines];

/// An empty home and index, indexed by the `Lines` adapter only.
pub struct LinesHome {
    pub fx: Fixture,
}

impl LinesHome {
    pub fn new() -> Self {
        let fx = Fixture::empty();
        for store in ["new", "old"] {
            fs::create_dir_all(fx.home.path().join("fake").join(store)).unwrap();
        }
        LinesHome { fx }
    }

    pub fn write(&self, rel: &str, lines: &[(&str, &str)]) {
        let body: String = lines.iter().map(|(id, t)| format!("{id}\t{t}\n")).collect();
        fs::write(self.path(rel), body).unwrap();
    }

    pub fn remove(&self, rel: &str) {
        fs::remove_file(self.path(rel)).unwrap();
    }

    /// Writes `config.toml`.
    pub fn config(&self, text: &str) {
        fs::write(self.fx.aigrep_home.path().join("config.toml"), text).unwrap();
    }

    /// `fake/<rel>` in the home.
    pub fn path(&self, rel: &str) -> PathBuf {
        self.fx.home.path().join("fake").join(rel)
    }

    pub fn open(&self) -> Aigrep {
        self.try_open().unwrap()
    }

    pub fn try_open(&self) -> aigrep_core::Result<Aigrep> {
        Aigrep::open_with_adapters(self.fx.env(), LINES)
    }

    pub fn open_dropping_removed(&self) -> Aigrep {
        Aigrep::open_dropping_removed_with_adapters(self.fx.env(), LINES).unwrap()
    }
}

/// (session id, store) of every session matching `text`, sorted.
pub fn found(core: &Aigrep, text: &str) -> Vec<(String, String)> {
    let mut out: Vec<_> = core
        .search(&Query::literal(text))
        .unwrap()
        .groups
        .iter()
        .flat_map(|g| &g.sessions)
        .map(|s| (s.session.key.id.clone(), s.session.store.clone()))
        .collect();
    out.sort();
    out
}

pub fn pair(id: &str, store: &str) -> (String, String) {
    (id.to_string(), store.to_string())
}
