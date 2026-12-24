//! Seam 1: reveal re-reads a session from its store, unredacted, and export renders Markdown.

mod common;

use aigrep_core::export::{self, ExportOptions};
use aigrep_core::{Aigrep, HarnessId, Query, SessionHits, REDACTION_MARK};
use common::Fixture;

/// The fake secrets planted in `fixtures/secrets` (random; not real credentials).
const PLANTED: &str = "ghp_eJGSSuZoaI0pNbmzNeN6vtVu8JfWJ7pq3wET";

fn indexed(fx: &Fixture) -> Aigrep {
    let mut core = Aigrep::open(fx.env()).unwrap();
    core.rescan(&mut |_| {}).unwrap();
    core
}

fn first(core: &Aigrep, q: &str, h: HarnessId) -> SessionHits {
    let results = core.search(&Query::literal(q)).unwrap();
    results
        .groups
        .into_iter()
        .flat_map(|g| g.sessions)
        .find(|s| s.session.key.harness == h)
        .unwrap_or_else(|| panic!("no {h:?} hit for {q}"))
}

#[test]
fn reveal_rereads_the_session_from_its_store_unredacted() {
    let fx = Fixture::new("secrets");
    let core = indexed(&fx);
    let sr = first(&core, "planted token", HarnessId::Cla);
    let indexed = core.transcript(&sr.session.key).unwrap();
    assert!(indexed.messages[0].text.contains(REDACTION_MARK));

    let revealed = core.reveal(&sr.session).unwrap().expect("store is there");
    assert_eq!(revealed.messages.len(), indexed.messages.len());
    assert!(revealed.messages[0].text.contains(PLANTED));
    assert!(revealed.truncated.is_empty());
    // The index still never holds it.
    let again = core.transcript(&sr.session.key).unwrap();
    assert!(!again.messages[0].text.contains(PLANTED));
}

#[test]
fn reveal_of_a_session_whose_store_is_gone_is_none() {
    let fx = Fixture::new("secrets");
    let core = indexed(&fx);
    let sr = first(&core, "planted token", HarnessId::Cla);
    std::fs::remove_file(&sr.session.source_path).unwrap();
    assert!(core.reveal(&sr.session).unwrap().is_none());
}

#[test]
fn reveal_reads_sqlite_stores_from_a_fresh_snapshot() {
    let fx = Fixture::new("opc");
    let core = indexed(&fx);
    let sr = first(&core, "checkout slow", HarnessId::Opc);
    let revealed = core.reveal(&sr.session).unwrap().expect("store is there");
    assert!(revealed
        .messages
        .iter()
        .any(|m| m.text.contains("Why is checkout slow?")));
    let snapshots = fx.aigrep_home.path().join("snapshots");
    assert!(!snapshots.exists(), "the snapshot copy is deleted");
}

#[test]
fn export_keeps_secrets_redacted_unless_asked() {
    let fx = Fixture::new("secrets");
    let core = indexed(&fx);
    let sr = first(&core, "planted token", HarnessId::Cla);
    let hits: Vec<_> = sr
        .hits
        .iter()
        .map(|h| (h.hit.msg_idx, h.hit.ranges.clone()))
        .collect();
    let indexed = core.transcript(&sr.session.key).unwrap();
    let opts = ExportOptions::default();
    let md = export::markdown(&sr.session, &indexed.messages, &hits, &opts);
    assert!(!md.contains(PLANTED));
    assert!(md.contains("ghp_…████████"));

    let revealed = core.reveal(&sr.session).unwrap().unwrap();
    // Even fed the revealed text, a redacted export redacts.
    let md = export::markdown(&sr.session, &revealed.messages, &hits, &opts);
    assert!(!md.contains(PLANTED));

    let clear = ExportOptions {
        redact: false,
        bold_hits: true,
        ..opts
    };
    let md = export::markdown(&sr.session, &revealed.messages, &hits, &clear);
    assert!(md.contains(PLANTED));
    assert!(
        md.contains("**planted token**") || md.contains("**planted**"),
        "{md}"
    );
}

#[test]
fn an_export_redacts_the_language_and_the_path_of_a_code_message() {
    let fx = Fixture::new("cla");
    let core = indexed(&fx);
    let sr = first(&core, "rate limit", HarnessId::Cla);
    let mut t = core.transcript(&sr.session.key).unwrap();
    let m = &mut t.messages[0];
    m.role = aigrep_core::Role::Code;
    // A line that opens a code block, "```export GH=…", gives the language.
    m.lang = Some(format!("export GH={PLANTED}"));
    m.files = vec![format!("/tmp/{PLANTED}/a.rs").into()];

    let md = export::markdown(&sr.session, &t.messages, &[], &ExportOptions::default());
    assert!(!md.contains(PLANTED), "{md}");
    let clear = ExportOptions {
        redact: false,
        ..ExportOptions::default()
    };
    let md = export::markdown(&sr.session, &t.messages, &[], &clear);
    assert_eq!(md.matches(PLANTED).count(), 2, "{md}");
}

#[test]
fn export_markdown_of_a_fixture_session() {
    std::env::set_var("TZ", "UTC");
    let fx = Fixture::new("cla");
    let core = indexed(&fx);
    let sr = first(&core, "rate limit", HarnessId::Cla);
    let t = core.transcript(&sr.session.key).unwrap();
    let hits: Vec<_> = sr
        .hits
        .iter()
        .map(|h| (h.hit.msg_idx, h.hit.ranges.clone()))
        .collect();
    let all = ExportOptions {
        bold_hits: true,
        front_matter: true,
        ..ExportOptions::default()
    };
    insta::assert_snapshot!(
        "export_all_options",
        export::markdown(&sr.session, &t.messages, &hits, &all)
    );
    let bare = ExportOptions {
        tools: false,
        shell_output: false,
        ..ExportOptions::default()
    };
    insta::assert_snapshot!(
        "export_without_tools_or_output",
        export::markdown(&sr.session, &t.messages, &hits, &bare)
    );
    assert_eq!(
        export::file_name(&sr.session),
        format!(
            "{} {} cla {}.md",
            sr.session
                .updated
                .with_timezone(&chrono::Local)
                .format("%Y-%m-%d"),
            sr.session
                .project
                .as_ref()
                .unwrap()
                .file_name()
                .unwrap()
                .to_string_lossy(),
            &sr.session.key.id[..8]
        )
    );
}
