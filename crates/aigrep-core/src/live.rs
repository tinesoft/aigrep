//! Live indexing: a background thread that owns the write connection, rescans on open, on
//! request and when a store changes, and streams [`IndexEvent`]s to whoever runs it (the TUI).
//!
//! Stores are followed with a `notify` watcher on each store root, debounced; if a root can't be
//! watched, every rescan key is polled on an interval instead. Readers see each batch as soon as
//! it commits through their own connection ([`Aigrep::reader`]).

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use notify::{EventKind, RecursiveMode, Watcher};

use crate::adapters::Adapter;
use crate::{Aigrep, Env, HarnessId, IndexProgress, IndexState, RescanSummary};

/// How an [`Indexer`] follows the stores.
#[derive(Debug, Clone)]
pub struct LiveOptions {
    /// Watch the store roots with `notify`.
    pub watch: bool,
    /// How long after the first change a rescan starts, so bursts of writes become one rescan.
    pub debounce: Duration,
    /// Rescan on this interval when a root can't be watched (or `watch` is off).
    pub poll: Option<Duration>,
    /// While watching, look this often for the first store files of harnesses that have none
    /// yet (nothing to watch): a harness installed while aigrep runs is followed from its first
    /// session on.
    pub discover: Option<Duration>,
    /// Follow the stores at all (`[index] watch`). Off, there is neither watching nor polling:
    /// the indexer rescans on open and on request only, until [`Indexer::follow`] turns it on.
    pub follow: bool,
}

impl Default for LiveOptions {
    /// Watching, debounced ~500 ms, polling every 30 s where watching fails, looking for new
    /// stores every 5 s.
    fn default() -> Self {
        LiveOptions {
            watch: true,
            debounce: Duration::from_millis(500),
            poll: Some(Duration::from_secs(30)),
            discover: Some(Duration::from_secs(5)),
            follow: true,
        }
    }
}

impl LiveOptions {
    /// No watching and no polling: rescans only on open and on request.
    pub fn manual() -> Self {
        LiveOptions {
            watch: false,
            poll: None,
            ..LiveOptions::default()
        }
    }

    /// These options, following the stores or not ([`LiveOptions::follow`]).
    pub fn following(self, follow: bool) -> Self {
        LiveOptions { follow, ..self }
    }
}

/// Why a rescan started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trigger {
    /// The rescan every run starts with; says what opening found.
    Open(IndexState),
    /// A watched store changed.
    Changed,
    /// The polling interval came round.
    Poll,
    /// [`Indexer::reindex`]: every store file is re-read.
    Reindex,
    /// [`Indexer::rescan_harness`]: one harness's stores.
    Harness(HarnessId),
}

/// How the stores are followed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Watching {
    /// Neither watching nor polling.
    Off,
    /// Every root is watched.
    Live { roots: usize },
    /// Polling every `every`; `why` says why watching isn't enough.
    Polling { every: Duration, why: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IndexEvent {
    Started(Trigger),
    /// After each commit (and once before the first file is read).
    Progress(IndexProgress),
    /// The rescan ended; the error is its message.
    Finished(Result<RescanSummary, String>),
    Watching(Watching),
}

enum Cmd {
    Reindex,
    Harness(HarnessId),
    Changed(Vec<PathBuf>),
    Follow(bool),
    Stop,
}

/// A running background indexer. Dropping it stops it after the rescan in progress.
pub struct Indexer {
    cmds: Sender<Cmd>,
    events: Receiver<IndexEvent>,
}

impl Indexer {
    /// Moves `core` (the write connection) to a new thread, which rescans straight away and
    /// then follows the stores as `options` say.
    pub fn spawn(core: Aigrep, options: LiveOptions) -> Indexer {
        let (cmds, cmd_rx) = mpsc::channel();
        let (ev_tx, events) = mpsc::channel();
        let watcher_tx = cmds.clone();
        thread::Builder::new()
            .name("aigrep-indexer".into())
            .spawn(move || Worker::new(core, options, ev_tx, watcher_tx).run(cmd_rx))
            .expect("spawn the indexer thread");
        Indexer { cmds, events }
    }

    /// Re-reads every store file (`ctrl-r`).
    pub fn reindex(&self) {
        let _ = self.cmds.send(Cmd::Reindex);
    }

    /// Rescans one harness's stores (Sources' `enter`).
    pub fn rescan_harness(&self, harness: HarnessId) {
        let _ = self.cmds.send(Cmd::Harness(harness));
    }

    /// Starts or stops following the stores (watching, or polling where watching fails), at
    /// once. Turning it on rescans, to catch up with what changed meanwhile.
    pub fn follow(&self, on: bool) {
        let _ = self.cmds.send(Cmd::Follow(on));
    }

    /// The next event, if one is waiting.
    pub fn try_recv(&self) -> Option<IndexEvent> {
        self.events.try_recv().ok()
    }
}

impl Drop for Indexer {
    fn drop(&mut self) {
        let _ = self.cmds.send(Cmd::Stop);
    }
}

/// A folder followed for one harness.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Root {
    pub harness: HarnessId,
    pub path: PathBuf,
    pub recursive: bool,
}

struct Worker {
    core: Aigrep,
    options: LiveOptions,
    events: Sender<IndexEvent>,
    /// Where the watcher sends what changed.
    cmds: Sender<Cmd>,
    follow: bool,
    watcher: Option<notify::RecommendedWatcher>,
    roots: Vec<Root>,
    failed: Option<String>,
}

impl Worker {
    fn new(
        core: Aigrep,
        options: LiveOptions,
        events: Sender<IndexEvent>,
        cmds: Sender<Cmd>,
    ) -> Self {
        let mut worker = Worker {
            core,
            follow: options.follow,
            options,
            events,
            cmds,
            watcher: None,
            roots: vec![],
            failed: None,
        };
        worker.start_watcher();
        worker
    }

    /// Creates the watcher, when following with watching on.
    fn start_watcher(&mut self) {
        self.failed = None;
        if !(self.follow && self.options.watch) {
            return;
        }
        let cmds = self.cmds.clone();
        let handler = move |res: notify::Result<notify::Event>| {
            if let Ok(ev) = res {
                if !matches!(ev.kind, EventKind::Access(_)) {
                    let _ = cmds.send(Cmd::Changed(ev.paths));
                }
            }
        };
        match notify::recommended_watcher(handler) {
            Ok(w) => self.watcher = Some(w),
            Err(e) => self.failed = Some(format!("watching unavailable · {e}")),
        }
    }

    /// Starts or stops following the stores.
    fn set_follow(&mut self, on: bool) {
        self.follow = on;
        if on {
            self.start_watcher();
            self.follow_roots();
        } else {
            self.watcher = None;
            self.roots.clear();
            self.failed = None;
        }
        self.send(IndexEvent::Watching(self.watching()));
    }

    fn send(&self, ev: IndexEvent) {
        let _ = self.events.send(ev);
    }

    fn run(mut self, cmds: Receiver<Cmd>) {
        self.follow_roots();
        self.send(IndexEvent::Watching(self.watching()));
        let open = Trigger::Open(self.core.state());
        self.rescan(open, None);

        let mut pending: HashSet<HarnessId> = HashSet::new();
        let mut due: Option<Instant> = None;
        let mut poll = self.poll_every();
        let mut next_poll = poll.map(|p| Instant::now() + p);
        let mut discover = self.discover_every();
        let mut next_discover = discover.map(|d| Instant::now() + d);
        let index_dir = self.core.env.index_dir();
        loop {
            let wake = [due, next_poll, next_discover].into_iter().flatten().min();
            let wait = wake.map_or(Duration::from_secs(3600), |w| {
                w.saturating_duration_since(Instant::now())
            });
            match cmds.recv_timeout(wait) {
                Ok(Cmd::Stop) | Err(RecvTimeoutError::Disconnected) => return,
                Ok(Cmd::Reindex) => self.rescan(Trigger::Reindex, None),
                Ok(Cmd::Harness(h)) => self.rescan(Trigger::Harness(h), Some(&[h])),
                Ok(Cmd::Follow(on)) if on != self.follow => {
                    self.set_follow(on);
                    pending.clear();
                    due = None;
                    poll = self.poll_every();
                    next_poll = poll.map(|p| Instant::now() + p);
                    discover = self.discover_every();
                    next_discover = discover.map(|d| Instant::now() + d);
                    if on {
                        self.rescan(Trigger::Changed, None);
                    }
                }
                Ok(Cmd::Follow(_)) => {}
                // Changes noticed just before the watcher stopped.
                Ok(Cmd::Changed(_)) if !self.follow => {}
                Ok(Cmd::Changed(paths)) => {
                    let before = pending.len();
                    for path in paths.iter().filter(|p| !p.starts_with(&index_dir)) {
                        pending.extend(
                            self.roots
                                .iter()
                                .filter(|r| path.starts_with(&r.path))
                                .map(|r| r.harness),
                        );
                    }
                    if pending.len() > before || (!pending.is_empty() && due.is_none()) {
                        due.get_or_insert_with(|| Instant::now() + self.options.debounce);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
            if let (Some(d), Some(at)) = (discover, next_discover) {
                if at <= Instant::now() {
                    let found = self.new_stores();
                    if !found.is_empty() {
                        pending.extend(found);
                        due = Some(Instant::now());
                    }
                    next_discover = Some(Instant::now() + d);
                }
            }
            let now = Instant::now();
            if due.is_some_and(|d| d <= now) {
                due = None;
                let harnesses: Vec<HarnessId> = pending.drain().collect();
                self.rescan(Trigger::Changed, Some(&harnesses));
                // New store folders (a first session, a new project) get watched too.
                let watched = self.roots.len();
                self.follow_roots();
                if self.roots.len() != watched {
                    self.send(IndexEvent::Watching(self.watching()));
                }
            }
            if let (Some(p), Some(at)) = (poll, next_poll) {
                if at <= Instant::now() {
                    self.rescan(Trigger::Poll, None);
                    next_poll = Some(Instant::now() + p);
                }
            }
        }
    }

    fn poll_every(&self) -> Option<Duration> {
        let needed = self.watcher.is_none() || self.failed.is_some();
        self.options.poll.filter(|_| self.follow && needed)
    }

    fn discover_every(&self) -> Option<Duration> {
        self.options.discover.filter(|_| self.watcher.is_some())
    }

    fn watching(&self) -> Watching {
        match (self.poll_every(), &self.watcher) {
            (Some(every), _) => Watching::Polling {
                every,
                why: self
                    .failed
                    .clone()
                    .unwrap_or_else(|| "watching is off".into()),
            },
            (None, Some(_)) => Watching::Live {
                roots: self.roots.len(),
            },
            (None, None) => Watching::Off,
        }
    }

    /// Watches every root not watched yet.
    fn follow_roots(&mut self) {
        let Some(watcher) = self.watcher.as_mut() else {
            return;
        };
        for root in watch_roots(self.core.adapters, &self.core.env) {
            if self.roots.iter().any(|r| r.path == root.path) || !root.path.exists() {
                continue;
            }
            let mode = if root.recursive {
                RecursiveMode::Recursive
            } else {
                RecursiveMode::NonRecursive
            };
            match watcher.watch(&root.path, mode) {
                Ok(()) => self.roots.push(root),
                Err(e) => {
                    self.failed.get_or_insert_with(|| {
                        format!("can't watch {} · {e}", root.path.display())
                    });
                }
            }
        }
    }

    /// Harnesses with no watched folder whose stores now hold files.
    fn new_stores(&self) -> Vec<HarnessId> {
        self.core
            .adapters
            .iter()
            .filter(|a| !self.roots.iter().any(|r| r.harness == a.info().id))
            .filter(|a| !a.discover(&self.core.env).is_empty())
            .map(|a| a.info().id)
            .collect()
    }

    fn rescan(&mut self, why: Trigger, harnesses: Option<&[HarnessId]>) {
        self.send(IndexEvent::Started(why));
        let events = self.events.clone();
        let mut progress = |p: IndexProgress| {
            let _ = events.send(IndexEvent::Progress(p));
        };
        let result = match (why, harnesses) {
            (Trigger::Reindex, _) => self.core.reindex(&mut progress),
            (_, Some(hs)) => self.core.rescan_harnesses(hs, &mut progress),
            (_, None) => self.core.rescan(&mut progress),
        };
        self.send(IndexEvent::Finished(result.map_err(|e| e.to_string())));
    }
}

/// The folders to follow: an adapter's own `watch_roots`, else, per store, the deepest folder
/// holding all its files (recursive). When that folder would be the home directory or above it
/// (stores spread over project folders), each file's own folder instead (not recursive).
pub(crate) fn watch_roots(adapters: &[&dyn Adapter], env: &Env) -> Vec<Root> {
    let mut roots: Vec<Root> = vec![];
    let mut add = |root: Root| {
        if !roots.iter().any(|r| r.path == root.path) {
            roots.push(root);
        }
    };
    for adapter in adapters {
        let harness = adapter.info().id;
        let own = adapter.watch_roots(env);
        if !own.is_empty() {
            for path in own {
                add(Root {
                    harness,
                    path,
                    recursive: true,
                });
            }
            continue;
        }
        let files = adapter.discover(env);
        let mut stores: Vec<&str> = files.iter().map(|f| f.store).collect();
        stores.sort_unstable();
        stores.dedup();
        for store in stores {
            let dirs: Vec<&Path> = files
                .iter()
                .filter(|f| f.store == store)
                .filter_map(|f| f.path.parent())
                .collect();
            let Some(common) = common_ancestor(&dirs) else {
                continue;
            };
            if env.home().starts_with(&common) || common.parent().is_none() {
                for dir in dirs {
                    add(Root {
                        harness,
                        path: dir.to_path_buf(),
                        recursive: false,
                    });
                }
            } else {
                add(Root {
                    harness,
                    path: common,
                    recursive: true,
                });
            }
        }
    }
    roots
}

fn common_ancestor(dirs: &[&Path]) -> Option<PathBuf> {
    let mut common = dirs.first()?.to_path_buf();
    for dir in &dirs[1..] {
        while !dir.starts_with(&common) {
            if !common.pop() {
                return None;
            }
        }
    }
    Some(common)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_common_ancestor_of_folders() {
        let a = Path::new("/h/.codex/sessions/2026/01/02");
        let b = Path::new("/h/.codex/sessions/2026/02/03");
        assert_eq!(
            common_ancestor(&[a, b]),
            Some(PathBuf::from("/h/.codex/sessions/2026"))
        );
        assert_eq!(common_ancestor(&[a]), Some(a.to_path_buf()));
        assert_eq!(common_ancestor(&[]), None);
    }
}
