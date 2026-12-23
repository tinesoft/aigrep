//! Seam 1: sessions their harness no longer keeps, through the `aigrep-core` facade.

mod common;

use std::fs;

use aigrep_core::actions::Resume;
use aigrep_core::{Aigrep, HarnessId, Query, RescanSummary, SessionKey, SessionSummary};
use common::lines::{found, pair, LinesHome};
use common::Fixture;

const DELETE: &str = "[index]\nremoved = \"delete\"\n";

fn rescan(core: &mut Aigrep) -> RescanSummary {
    core.rescan(&mut |_| {}).unwrap()
}

/// (removed sessions kept, session copies deleted) by one more rescan.
fn kept_and_deleted(core: &mut Aigrep) -> (usize, usize) {
    let s = rescan(core);
    (s.sessions_kept, s.sessions_deleted)
}

fn session(core: &Aigrep, id: &str) -> Option<SessionSummary> {
    core.session(&SessionKey {
        harness: HarnessId::Aid,
        id: id.into(),
    })
    .unwrap()
}

/// Whether the session is a removed one; `None` when the index doesn't hold it.
fn removed(core: &Aigrep, id: &str) -> Option<bool> {
    session(core, id).map(|s| s.removed)
}

#[test]
fn a_session_whose_store_file_is_gone_is_kept_as_removed() {
    let home = LinesHome::new();
    home.write("new/a.txt", &[("s1", "alpha")]);
    home.write("new/b.txt", &[("s2", "alpha")]);
    let mut core = home.open();
    rescan(&mut core);
    assert_eq!(removed(&core, "s1"), Some(false));

    home.remove("new/a.txt");
    let summary = rescan(&mut core);

    assert_eq!(summary.files_removed, 1);
    assert_eq!((summary.sessions_kept, summary.sessions_deleted), (1, 0));
    assert_eq!(removed(&core, "s1"), Some(true));
    assert_eq!(removed(&core, "s2"), Some(false));
    assert_eq!(
        found(&core, "alpha"),
        [pair("s1", "new"), pair("s2", "new")]
    );
    let key = session(&core, "s1").unwrap().key;
    assert_eq!(core.session_messages(&key).unwrap()[0].text, "alpha");
    // Nothing more to report the next time.
    let again = rescan(&mut core);
    assert_eq!(again.files_removed, 0);
    assert_eq!((again.sessions_kept, again.sessions_deleted), (0, 0));
    assert_eq!(core.removed_count().unwrap(), 1);
}

#[test]
fn a_session_its_file_no_longer_emits_is_kept_as_removed_until_it_is_back() {
    let home = LinesHome::new();
    home.write("new/a.txt", &[("s1", "alpha"), ("s2", "bravo")]);
    let mut core = home.open();
    rescan(&mut core);

    home.write("new/a.txt", &[("s1", "alpha")]);
    assert_eq!(kept_and_deleted(&mut core), (1, 0));
    assert_eq!(removed(&core, "s1"), Some(false));
    assert_eq!(removed(&core, "s2"), Some(true));

    home.write("new/a.txt", &[("s1", "alpha more"), ("s2", "bravo")]);
    assert_eq!(kept_and_deleted(&mut core), (0, 0));
    assert_eq!(removed(&core, "s2"), Some(false));
    assert_eq!(core.removed_count().unwrap(), 0);
}

#[test]
fn a_session_that_was_only_rewritten_is_not_removed_and_keeps_no_old_message() {
    let home = LinesHome::new();
    home.write("new/a.txt", &[("s1", "alpha"), ("s1", "bravo")]);
    let mut core = home.open();
    rescan(&mut core);

    home.write("new/a.txt", &[("s1", "summary")]);
    assert_eq!(kept_and_deleted(&mut core), (0, 0));

    assert_eq!(removed(&core, "s1"), Some(false));
    assert_eq!(found(&core, "bravo"), []);
}

#[test]
fn a_store_that_was_missing_comes_back_as_it_was() {
    // An unmounted drive looks like a store the harness emptied.
    let home = LinesHome::new();
    home.write("new/a.txt", &[("s1", "alpha"), ("s2", "alpha")]);
    let mut core = home.open();
    rescan(&mut core);
    let away = home.fx.home.path().join("away");
    fs::rename(home.path("new"), &away).unwrap();
    assert_eq!(kept_and_deleted(&mut core), (2, 0));
    assert_eq!(removed(&core, "s1"), Some(true));

    // The very same file: same time, same size.
    fs::rename(&away, home.path("new")).unwrap();
    assert_eq!(kept_and_deleted(&mut core), (0, 0));
    assert_eq!(removed(&core, "s1"), Some(false));
    assert_eq!(removed(&core, "s2"), Some(false));
}

#[test]
fn a_session_is_removed_only_once_every_copy_is_gone() {
    let home = LinesHome::new();
    home.write("old/a.txt", &[("dup", "charlie old")]);
    home.write("new/b.txt", &[("dup", "charlie new")]);
    let mut core = home.open();
    rescan(&mut core);

    home.remove("new/b.txt");
    assert_eq!(kept_and_deleted(&mut core), (0, 1));
    assert_eq!(removed(&core, "dup"), Some(false));
    assert_eq!(found(&core, "charlie"), [pair("dup", "old")]);

    home.remove("old/a.txt");
    assert_eq!(kept_and_deleted(&mut core), (1, 0));
    assert_eq!(removed(&core, "dup"), Some(true));
    assert_eq!(found(&core, "charlie"), [pair("dup", "old")]);
}

#[test]
fn copies_gone_together_are_one_removed_session_from_the_best_store() {
    let home = LinesHome::new();
    home.write("old/a.txt", &[("dup", "charlie")]);
    home.write("new/b.txt", &[("dup", "charlie")]);
    let mut core = home.open();
    rescan(&mut core);

    home.remove("old/a.txt");
    home.remove("new/b.txt");
    assert_eq!(kept_and_deleted(&mut core), (1, 1));
    assert_eq!(core.removed_count().unwrap(), 1);
    assert_eq!(found(&core, "charlie"), [pair("dup", "new")]);
}

#[test]
fn a_session_that_moved_to_another_file_is_not_removed() {
    let home = LinesHome::new();
    home.write("new/a.txt", &[("s1", "alpha")]);
    let mut core = home.open();
    rescan(&mut core);

    fs::rename(home.path("new/a.txt"), home.path("new/z.txt")).unwrap();
    assert_eq!(kept_and_deleted(&mut core), (0, 1));
    assert_eq!(removed(&core, "s1"), Some(false));
    assert_eq!(found(&core, "alpha"), [pair("s1", "new")]);
}

#[test]
fn a_store_file_that_cannot_be_read_removes_nothing_whatever_the_setting() {
    for config in ["", DELETE] {
        let home = LinesHome::new();
        home.config(config);
        home.write("new/a.txt", &[("s1", "alpha")]);
        let mut core = home.open();
        rescan(&mut core);

        // A folder in its place: found, but reading it fails.
        let away = home.fx.home.path().join("away.txt");
        fs::rename(home.path("new/a.txt"), &away).unwrap();
        fs::create_dir(home.path("new/a.txt")).unwrap();
        assert_eq!(kept_and_deleted(&mut core), (0, 0));
        assert_eq!(removed(&core, "s1"), Some(false));

        // It is read again even when it didn't change since.
        assert_eq!(rescan(&mut core).files_read, 1);
        fs::remove_dir(home.path("new/a.txt")).unwrap();
        fs::rename(&away, home.path("new/a.txt")).unwrap();
        rescan(&mut core);
        assert_eq!(rescan(&mut core).files_read, 0);
        assert_eq!(removed(&core, "s1"), Some(false));
    }
}

#[test]
fn switching_to_delete_drops_the_removed_sessions_already_kept() {
    let home = LinesHome::new();
    home.write("new/a.txt", &[("s1", "alpha")]);
    home.write("new/b.txt", &[("s2", "alpha")]);
    home.write("new/c.txt", &[("s3", "alpha")]);
    let mut core = home.open();
    rescan(&mut core);
    home.remove("new/a.txt");
    rescan(&mut core);

    home.config(DELETE);
    home.remove("new/b.txt");
    let summary = rescan(&mut core);

    assert_eq!((summary.sessions_kept, summary.sessions_deleted), (0, 2));
    assert_eq!(summary.kept_sessions_deleted, 1);
    assert_eq!(found(&core, "alpha"), [pair("s3", "new")]);
}

#[test]
fn hiding_subagent_sessions_removes_none_and_hides_the_removed_ones_too() {
    let home = LinesHome::new();
    home.write("new/a.txt", &[("sub-1", "alpha")]);
    home.write("new/b.txt", &[("sub-2", "alpha")]);
    let mut core = home.open();
    rescan(&mut core);

    home.config("[index]\nsubagents = false\n");
    assert_eq!(kept_and_deleted(&mut core), (0, 0));
    assert_eq!(removed(&core, "sub-1"), Some(false));
    home.remove("new/a.txt");
    assert_eq!(kept_and_deleted(&mut core), (1, 0));
    assert_eq!(removed(&core, "sub-1"), Some(true));

    let hidden = Query::literal("alpha").with_subagents(false);
    assert_eq!(core.search(&hidden).unwrap().session_count, 0);
    assert_eq!(found(&core, "alpha").len(), 2);
    // Hidden or not, pruning drops it, so the count covers it.
    assert_eq!(core.removed_count().unwrap(), 1);
    assert_eq!(core.prune_removed().unwrap(), 1);
}

#[test]
fn sessions_outside_the_project_roots_leave_the_index() {
    // Aider's histories are found under `project_roots`: narrowing it isn't the harness removing
    // sessions, and the files are still there.
    let fx = Fixture::empty();
    let history = fx.home.path().join("code/app/.aider.chat.history.md");
    fs::create_dir_all(history.parent().unwrap()).unwrap();
    fs::write(
        &history,
        "\n# aider chat started at 2026-11-01 10:00:00\n\n#### alpha question\n\nan answer\n\
         \n# aider chat started at 2026-11-02 10:00:00\n\n#### bravo question\n\nan answer\n",
    )
    .unwrap();
    let mut core = Aigrep::open(fx.env()).unwrap();
    rescan(&mut core);
    assert_eq!(found(&core, "question").len(), 2);
    // The first session was cut from the file, so it's a removed one.
    fs::write(
        &history,
        "\n# aider chat started at 2026-11-02 10:00:00\n\n#### bravo question\n\nan answer\n",
    )
    .unwrap();
    assert_eq!(kept_and_deleted(&mut core), (1, 0));

    fs::write(
        fx.aigrep_home.path().join("config.toml"),
        "project_roots = [\"elsewhere\"]\n",
    )
    .unwrap();
    assert_eq!(kept_and_deleted(&mut core), (0, 1));
    assert_eq!(found(&core, "bravo"), []);
    assert_eq!(found(&core, "alpha").len(), 1, "the removed one stays");
}

#[test]
fn pruning_drops_every_removed_session_and_says_how_many() {
    let home = LinesHome::new();
    home.write("new/a.txt", &[("s1", "alpha"), ("s2", "alpha")]);
    home.write("new/b.txt", &[("s3", "alpha"), ("s4", "alpha")]);
    let mut core = home.open();
    rescan(&mut core);
    home.remove("new/a.txt");
    home.write("new/b.txt", &[("s3", "alpha")]);
    rescan(&mut core);

    assert_eq!(core.removed_count().unwrap(), 3);
    assert_eq!(core.prune_removed().unwrap(), 3);
    assert_eq!(core.prune_removed().unwrap(), 0);
    assert_eq!(core.removed_count().unwrap(), 0);
    assert_eq!(found(&core, "alpha"), [pair("s3", "new")]);

    // A pruned session its store holds after all is indexed again.
    home.write("new/a.txt", &[("s1", "alpha"), ("s2", "alpha")]);
    rescan(&mut core);
    assert_eq!(found(&core, "alpha").len(), 3);
}

#[test]
fn the_removed_facet_keeps_or_leaves_out_removed_sessions() {
    let home = LinesHome::new();
    home.write("new/a.txt", &[("gone", "alpha")]);
    home.write("new/b.txt", &[("here", "alpha")]);
    let mut core = home.open();
    rescan(&mut core);
    home.remove("new/a.txt");
    rescan(&mut core);

    let ids = |query: &str| -> Vec<String> {
        found(&core, query).into_iter().map(|(id, _)| id).collect()
    };
    assert_eq!(ids("alpha"), ["gone", "here"]);
    assert_eq!(ids("alpha removed:yes"), ["gone"]);
    assert_eq!(ids("alpha -removed:no"), ["gone"]);
    assert_eq!(ids("alpha removed:NO"), ["here"]);
    assert_eq!(ids("alpha removed:yes,no"), ["gone", "here"]);
    assert_eq!(ids("removed:yes"), ["gone"], "without free text");
}

#[test]
fn a_removed_session_can_be_neither_resumed_nor_revealed() {
    let fx = Fixture::new("cla");
    let mut core = Aigrep::open(fx.env()).unwrap();
    rescan(&mut core);
    let find = |core: &Aigrep| {
        core.search(&Query::literal("rate limit harness:cla"))
            .unwrap()
            .groups[0]
            .sessions
            .iter()
            .map(|s| s.session.clone())
            .find(|s| s.key.id.starts_with("22222222"))
            .unwrap()
    };
    let before = find(&core);
    assert_eq!(Resume::of(&before).off(), None);
    assert!(core.reveal(&before).unwrap().is_some());

    let text = fs::read(&before.source_path).unwrap();
    fs::remove_file(&before.source_path).unwrap();
    rescan(&mut core);

    let after = find(&core);
    assert!(after.removed);
    assert_eq!(Resume::of(&after).off(), Some("removed from its store"));
    // Even with a file at its path again, until a rescan has read it.
    fs::write(&before.source_path, text).unwrap();
    assert!(core.reveal(&after).unwrap().is_none());
}

#[test]
fn a_store_file_that_is_gone_no_longer_counts_in_sources() {
    let home = LinesHome::new();
    home.write("new/a.txt", &[("s1", "alpha")]);
    home.write("new/b.txt", &[("s2", "alpha")]);
    let mut core = home.open();
    rescan(&mut core);
    let bytes = core.stats().unwrap().store_bytes;
    home.remove("new/a.txt");
    rescan(&mut core);

    let source = &core.sources().unwrap()[0];
    assert_eq!((source.files, source.sessions), (1, 2));
    assert_eq!(source.removed, 1);
    assert_eq!(core.stats().unwrap().removed, 1);
    assert_eq!(source.bytes, bytes / 2);
    assert_eq!(core.stats().unwrap().store_bytes, bytes / 2);
}
