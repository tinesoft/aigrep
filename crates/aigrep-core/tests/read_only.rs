//! The read-only guarantee: indexing every fixture store never writes to a store.

mod common;

use std::collections::hash_map::DefaultHasher;
use std::collections::BTreeMap;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use aigrep_core::{Aigrep, HarnessId, Query};
use common::Fixture;

/// What the guard compares for every file and directory: kind, size, mtime and content hash.
#[derive(Debug, PartialEq, Eq)]
struct Entry {
    dir: bool,
    size: u64,
    mtime: SystemTime,
    hash: u64,
}

fn tree(root: &Path) -> BTreeMap<PathBuf, Entry> {
    let mut out = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(path) = stack.pop() {
        let meta = fs::symlink_metadata(&path).unwrap();
        let mut hasher = DefaultHasher::new();
        if meta.is_dir() {
            for entry in fs::read_dir(&path).unwrap() {
                stack.push(entry.unwrap().path());
            }
        } else {
            fs::read(&path).unwrap().hash(&mut hasher);
        }
        out.insert(
            path.strip_prefix(root).unwrap().to_path_buf(),
            Entry {
                dir: meta.is_dir(),
                size: if meta.is_dir() { 0 } else { meta.len() },
                mtime: meta.modified().unwrap(),
                hash: hasher.finish(),
            },
        );
    }
    out
}

/// Sets every file and directory under `root` (and `root` itself) read-only, or back.
fn set_read_only(root: &Path, read_only: bool) {
    let meta = fs::symlink_metadata(root).unwrap();
    if meta.is_dir() {
        for entry in fs::read_dir(root).unwrap() {
            set_read_only(&entry.unwrap().path(), read_only);
        }
    }
    let mut perms = meta.permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    perms.set_readonly(read_only);
    fs::set_permissions(root, perms).unwrap();
}

#[test]
fn a_full_index_of_every_fixture_store_leaves_the_stores_untouched() {
    let fx = Fixture::all();
    let home = fx.home.path();
    set_read_only(home, true);
    let before = tree(home);

    let mut core = Aigrep::open(fx.env()).unwrap();
    let summary = core.rescan(&mut |_| {}).unwrap();
    let after = tree(home);
    set_read_only(home, false); // so the temp dir can be removed

    assert_eq!(before, after);
    assert!(summary.files_read > 0);
    // Snapshot copies of read-only stores are deleted too.
    let left: Vec<_> = fs::read_dir(fx.aigrep_home.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| !n.starts_with("index.db"))
        .collect();
    assert_eq!(left, Vec::<String>::new());
    // Every store was read, not refused for lack of write access.
    for (text, harness) in [
        ("rate limit", HarnessId::Cla),
        ("cent drift", HarnessId::Cdx),
        ("tile cache", HarnessId::Agy),
        ("geocoder", HarnessId::Agy),
        ("login test", HarnessId::Kir),
        ("cron job", HarnessId::Kir),
        ("flaky webhook", HarnessId::Cpc),
        ("slugify", HarnessId::Grk),
        ("checkout slow", HarnessId::Opc),
        ("checkout test flaky", HarnessId::Cpv),
        ("offline queue drop", HarnessId::Cur),
        ("verbose flag", HarnessId::Cur),
        ("tokenizer cache", HarnessId::Vib),
        ("webhook signature", HarnessId::Fdr),
        ("invoice export", HarnessId::Cnt),
        ("websocket reconnect", HarnessId::Zed),
        ("pagination", HarnessId::Gse),
        ("invoice tests", HarnessId::Dvn),
        ("coupon rounding", HarnessId::Aid),
        ("keepalive", HarnessId::Cln),
        ("request ids", HarnessId::Cln),
        ("cache the build", HarnessId::Cln),
        ("pdfkit", HarnessId::Kil),
        ("integer cents", HarnessId::Kil),
        ("nested quotes", HarnessId::Qwn),
    ] {
        let found = core.search(&Query::literal(text)).unwrap();
        let harnesses: Vec<_> = found.groups.iter().map(|g| g.harness).collect();
        assert!(harnesses.contains(&Some(harness)), "{text}: {harnesses:?}");
    }
}
