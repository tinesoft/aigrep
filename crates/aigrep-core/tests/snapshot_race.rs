//! Seam 1: SQLite stores are read through snapshot copies made in parallel, one thread per
//! adapter, under one shared `snapshots/` dir that each copy removes once it is empty. A copy
//! racing that removal must still be read, not skipped as unreadable.

mod common;

use aigrep_core::adapters::AdapterWarning;
use aigrep_core::Aigrep;
use common::Fixture;

#[test]
fn every_sqlite_store_is_read_on_every_rebuild() {
    let fx = Fixture::all();
    let mut core = Aigrep::open(fx.env()).unwrap();
    core.rebuild(&mut |_| {}).unwrap();
    let expected = core.stats().unwrap().harnesses;

    for round in 0..100 {
        core.rebuild(&mut |_| {}).unwrap();
        let snapshot_failures: Vec<String> = core
            .sources()
            .unwrap()
            .into_iter()
            .flat_map(|s| s.warnings)
            .filter_map(|w| match w {
                AdapterWarning::StoreUnreadable { path, why } if why.contains("snapshot") => {
                    Some(format!("{}: {why}", path.display()))
                }
                _ => None,
            })
            .collect();
        assert_eq!(snapshot_failures, Vec::<String>::new(), "round {round}");
        assert_eq!(core.stats().unwrap().harnesses, expected, "round {round}");
    }
}
