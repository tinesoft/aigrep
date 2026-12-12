//! Seam 1: the Sources list (per-harness counts, size, last indexed time, aggregated warnings)
//! and reindexing one harness.

mod common;

use aigrep_core::adapters::{registry, AdapterWarning};
use aigrep_core::{Aigrep, HarnessId, Source};
use common::{copy_tree, fixture_home, Fixture};

fn opened(fx: &Fixture) -> Aigrep {
    let mut core = Aigrep::open(fx.env()).unwrap();
    core.rescan(&mut |_| {}).unwrap();
    core
}

fn source(sources: &[Source], h: HarnessId) -> &Source {
    sources.iter().find(|s| s.info.id == h).unwrap()
}

#[test]
fn every_registered_adapter_is_listed_in_table_order() {
    let fx = Fixture::new("cla");
    let sources = opened(&fx).sources().unwrap();
    let ids: Vec<HarnessId> = sources.iter().map(|s| s.info.id).collect();
    let registered: Vec<HarnessId> = registry().iter().map(|a| a.info().id).collect();
    assert_eq!(ids, registered);
}

#[test]
fn a_found_harness_has_counts_size_and_an_indexed_time() {
    let fx = Fixture::new("cla");
    let sources = opened(&fx).sources().unwrap();
    let cla = source(&sources, HarnessId::Cla);
    assert!(cla.found());
    // main session + its subagent in /tmp/demo, one session in /tmp/gone.
    assert_eq!(cla.sessions, 3);
    assert!(cla.files >= 3);
    assert!(cla.bytes > 0);
    assert!(cla.indexed.is_some());
}

#[test]
fn a_harness_with_no_store_is_not_found() {
    let fx = Fixture::new("cla");
    let sources = opened(&fx).sources().unwrap();
    let cdx = source(&sources, HarnessId::Cdx);
    assert!(!cdx.found());
    assert_eq!((cdx.sessions, cdx.files, cdx.bytes), (0, 0, 0));
    assert_eq!(cdx.indexed, None);
    assert!(cdx.warnings.is_empty());
}

#[test]
fn warnings_are_aggregated_per_adapter() {
    // opencode's fixture has two files with bad records and a database without session tables.
    let fx = Fixture::new("opc");
    let sources = opened(&fx).sources().unwrap();
    let opc = source(&sources, HarnessId::Opc);
    let parse: Vec<_> = opc
        .warnings
        .iter()
        .filter(|w| matches!(w, AdapterWarning::ParseErrors { .. }))
        .collect();
    assert_eq!(parse.len(), 1, "{:?}", opc.warnings);
    assert!(matches!(
        parse[0],
        AdapterWarning::ParseErrors { count: 2, .. }
    ));
    assert!(opc.warnings.contains(&AdapterWarning::UnknownSchema {
        version: "opencode database without session tables".into()
    }));
}

#[test]
fn warnings_survive_a_rescan_that_reads_nothing() {
    let fx = Fixture::new("cla");
    let mut core = opened(&fx);
    let summary = core.rescan(&mut |_| {}).unwrap();
    assert_eq!(summary.files_read, 0);
    let sources = core.sources().unwrap();
    let cla = source(&sources, HarnessId::Cla);
    assert_eq!(
        cla.warnings,
        vec![AdapterWarning::ParseErrors {
            count: 1,
            first: "line 21: key must be a string at line 1 column 2".into()
        }]
    );
}

#[test]
fn reindexing_one_harness_reads_only_its_stores() {
    let fx = Fixture::new("cla");
    copy_tree(&fixture_home("cdx"), fx.home.path());
    let mut core = Aigrep::open(fx.env()).unwrap();
    let mut seen = vec![];
    core.rescan_harness(HarnessId::Cdx, &mut |p| seen.push(p.harness))
        .unwrap();
    assert!(seen.iter().all(|h| *h == HarnessId::Cdx));
    let sources = core.sources().unwrap();
    assert!(source(&sources, HarnessId::Cdx).found());
    assert!(!source(&sources, HarnessId::Cla).found());
}

#[test]
fn warnings_read_as_one_line_each() {
    let text = |w: AdapterWarning| w.to_string();
    assert_eq!(
        text(AdapterWarning::Encrypted { count: 7 }),
        "7 encrypted files · not indexed"
    );
    assert_eq!(
        text(AdapterWarning::Encrypted { count: 1 }),
        "1 encrypted file · not indexed"
    );
    assert_eq!(
        text(AdapterWarning::UnknownSchema {
            version: "event format 9".into()
        }),
        "unknown format · event format 9"
    );
    assert_eq!(
        text(AdapterWarning::ParseErrors {
            count: 3,
            first: "line 4: bad".into()
        }),
        "3 unreadable records · first: line 4: bad"
    );
    assert_eq!(
        text(AdapterWarning::StoreUnreadable {
            path: "/x/y.db".into(),
            why: "permission denied".into()
        }),
        "can't read /x/y.db · permission denied"
    );
}

#[test]
fn encrypted_files_are_summed_into_one_warning() {
    // Antigravity reports each legacy `.pb` conversation as its own `Encrypted { count: 1 }`.
    let fx = Fixture::new("agy");
    let sources = opened(&fx).sources().unwrap();
    let agy = source(&sources, HarnessId::Agy);
    let encrypted: Vec<_> = agy
        .warnings
        .iter()
        .filter(|w| matches!(w, AdapterWarning::Encrypted { .. }))
        .collect();
    assert_eq!(
        encrypted,
        vec![&AdapterWarning::Encrypted { count: 2 }],
        "{:?}",
        agy.warnings
    );
}
