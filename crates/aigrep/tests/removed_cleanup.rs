//! Seam 2: dropping removed sessions from the TUI. The cleanup in Sources and the command
//! palette, the `removed` setting, and the toast after a rescan applied a hand-edited one.

mod common;

use std::fs;

use aigrep::app::{Modal, Screen, ToastKind, Watch};
use aigrep::config::Config;
use common::{add_claude_session, add_fixture, config_text, selected_row, stable_screen, Harness};
use ratatui::crossterm::event::KeyCode;

const CDX: &str = ".codex/sessions/2026/12/01/\
                   rollout-2026-12-01T09-00-00-0193a1b2-c3d4-7e5f-8a9b-00000000000b.jsonl";

fn claude_file(i: usize) -> String {
    format!(".claude/projects/-tmp-old/{i:08}-0000-4000-8000-000000000000.jsonl")
}

/// The fixtures and three removed sessions: one of Codex CLI, two of Claude Code saying
/// "wallabyte".
fn harness() -> Harness {
    let (a, b) = (claude_file(1), claude_file(2));
    Harness::with_removed(
        Config::default(),
        &|home| {
            for i in [1, 2] {
                add_claude_session(home, i, "/tmp/old", "wallabyte question");
            }
        },
        &[CDX, &a, &b],
    )
}

fn toast(h: &Harness) -> (String, ToastKind) {
    let t = h.app.toast().expect("a toast");
    (t.text.clone(), t.kind)
}

fn sources(h: &mut Harness) {
    h.search("wallabyte");
    h.key(KeyCode::Char('S'));
    assert_eq!(h.app.screen(), Screen::Sources);
}

#[test]
fn sources_counts_the_removed_sessions_and_d_asks_before_dropping_them() {
    let mut h = harness();
    sources(&mut h);
    let screen = h.screen();
    assert!(
        screen.contains("┤ ⊘ 3 removed sessions kept · D clean up ├"),
        "{screen}"
    );
    assert!(
        screen.contains("enter reindex  ·  D clean up removed sessions"),
        "{screen}"
    );

    h.key(KeyCode::Char('D'));
    assert_eq!(h.app.modal(), Some(Modal::Cleanup { setting: false }));
    insta::assert_snapshot!(h.screen());
}

#[test]
fn confirming_the_cleanup_drops_them_and_says_how_many() {
    let mut h = harness();
    sources(&mut h);
    h.key(KeyCode::Char('D'));
    h.key(KeyCode::Enter);
    assert_eq!(h.app.modal(), None);
    assert_eq!(
        toast(&h),
        ("dropped 3 removed sessions".into(), ToastKind::Good)
    );
    assert!(h.screen().contains("┤ no removed sessions ├"));
    assert!(
        !config_text(&h).contains("removed"),
        "a cleanup leaves the setting alone"
    );
    h.key(KeyCode::Esc);
    assert!(h.screen().contains("0 hits"), "{}", h.screen());

    h.key(KeyCode::Char('S'));
    h.key(KeyCode::Char('D'));
    assert_eq!(h.app.modal(), None);
    assert_eq!(
        toast(&h),
        ("no removed sessions to clean up".into(), ToastKind::Info)
    );
}

#[test]
fn esc_keeps_the_removed_sessions() {
    let mut h = harness();
    sources(&mut h);
    h.click_text("D clean up ├");
    assert_eq!(h.app.modal(), Some(Modal::Cleanup { setting: false }));
    h.key(KeyCode::Esc);
    assert_eq!(h.app.modal(), None);
    assert!(h.screen().contains("⊘ 3 removed sessions kept"));
}

#[test]
fn the_palette_cleans_up_from_any_screen_and_leaves_a_dropped_transcript() {
    let mut h = harness();
    h.search("wallabyte");
    h.key(KeyCode::Char('v'));
    assert_eq!(h.app.screen(), Screen::Reader);
    h.key(KeyCode::Char(':'));
    h.chars("clean up");
    h.key(KeyCode::Enter);
    assert_eq!(h.app.modal(), Some(Modal::Cleanup { setting: false }));
    h.click_text("[enter] drop 3 sessions");
    assert_eq!(toast(&h).0, "dropped 3 removed sessions");
    assert_eq!(h.app.screen(), Screen::Results);
}

/// Opens Settings on the `removed sessions` row.
fn removed_row(h: &mut Harness) {
    h.shortcut('s');
    for _ in 0..40 {
        if selected_row(h).contains("removed sessions") {
            return;
        }
        h.key(KeyCode::Down);
    }
    panic!("no removed sessions row:\n{}", h.screen());
}

/// On the `removed sessions` row: switches to `delete`, until the sessions are counted. Then the
/// modal asks, or a toast says it switched.
fn switch_to_delete(h: &mut Harness, key: KeyCode) {
    h.key(key);
    let answered = |h: &mut Harness| h.app.modal().is_some() || h.app.toast().is_some();
    assert!(h.tick_until(20, answered), "never counted:\n{}", h.screen());
}

#[test]
fn switching_to_delete_asks_first_and_saves_only_once_confirmed() {
    let mut h = harness();
    removed_row(&mut h);
    assert!(selected_row(&mut h).contains("◂ keep ▸"));
    switch_to_delete(&mut h, KeyCode::Right);
    assert_eq!(h.app.modal(), Some(Modal::Cleanup { setting: true }));
    assert_eq!(config_text(&h), "");
    insta::assert_snapshot!(stable_screen(&mut h));

    h.key(KeyCode::Esc);
    assert!(selected_row(&mut h).contains("◂ keep ▸"));
    assert_eq!(config_text(&h), "");
    assert_eq!(h.app.toast(), None);

    switch_to_delete(&mut h, KeyCode::Left);
    h.key(KeyCode::Enter);
    assert!(selected_row(&mut h).contains("◂ delete ▸"));
    assert_eq!(
        config_text(&h).trim_start(),
        "[index]\nremoved = \"delete\"\n"
    );
    assert_eq!(
        toast(&h),
        (
            "dropped 3 removed sessions · removed is now \"delete\"".into(),
            ToastKind::Good
        )
    );
    assert!(h.screen().contains("removed = \"delete\""));
    h.key(KeyCode::Char('S'));
    assert!(h
        .screen()
        .contains("┤ removed sessions are dropped on rescan ├"));
}

#[test]
fn counting_for_the_switch_leaves_the_keys_free_and_asks_once() {
    let mut h = harness();
    removed_row(&mut h);
    h.key(KeyCode::Right);
    // Nothing waits for the stores: the count comes with a later tick.
    assert_eq!(h.app.modal(), None);
    assert!(selected_row(&mut h).contains("◂ keep ▸"));
    h.key(KeyCode::Right);
    h.key(KeyCode::Enter);
    assert_eq!(h.app.modal(), None);
    assert!(selected_row(&mut h).contains("◂ keep ▸"));
    assert_eq!(config_text(&h), "");

    assert!(h.tick_until(20, |h| h.app.modal().is_some()));
    assert_eq!(h.app.modal(), Some(Modal::Cleanup { setting: true }));
    assert!(h.screen().contains("this drops 3 removed sessions from"));
    h.key(KeyCode::Esc);
    assert!(!h.tick_until(1, |h| h.app.modal().is_some()), "asked twice");
    assert_eq!(config_text(&h), "");
}

#[test]
fn leaving_settings_while_it_counts_calls_the_switch_off() {
    // With removed sessions it would ask, without any it would switch.
    for mut h in [harness(), Harness::new()] {
        removed_row(&mut h);
        h.key(KeyCode::Right);
        h.key(KeyCode::Esc);
        assert_ne!(h.app.screen(), Screen::Settings);
        let answered = |h: &mut Harness| h.app.modal().is_some() || h.app.toast().is_some();
        assert!(!h.tick_until(1, answered), "{}", h.screen());
        assert_eq!(config_text(&h), "");

        removed_row(&mut h);
        switch_to_delete(&mut h, KeyCode::Right);
    }
}

#[test]
fn the_count_waits_for_another_modal_to_close() {
    let mut h = harness();
    removed_row(&mut h);
    h.key(KeyCode::Right);
    h.key(KeyCode::Char(':'));
    assert_eq!(h.app.modal(), Some(Modal::Palette));
    assert!(!h.tick_until(1, |h| h.app.modal() != Some(Modal::Palette)));
    h.key(KeyCode::Esc);
    assert!(h.tick_until(20, |h| h.app.modal().is_some()));
    assert_eq!(h.app.modal(), Some(Modal::Cleanup { setting: true }));
}

#[test]
fn a_session_that_vanishes_behind_another_modal_is_asked_about() {
    let mut h = Harness::new();
    removed_row(&mut h);
    h.key(KeyCode::Right);
    h.key(KeyCode::Char(':'));
    assert!(!h.tick_until(1, |h| h.app.modal() != Some(Modal::Palette)));
    fs::remove_file(h.home.path().join(CDX)).unwrap();
    h.key(KeyCode::Esc);
    let answered = |h: &mut Harness| h.app.modal().is_some() || h.app.toast().is_some();
    assert!(h.tick_until(20, answered), "never counted:\n{}", h.screen());
    assert_eq!(h.app.modal(), Some(Modal::Cleanup { setting: true }));
    assert!(h.screen().contains("this drops 1 removed session from"));
    assert_eq!(config_text(&h), "");
}

#[test]
fn with_no_removed_session_the_setting_switches_without_asking() {
    let mut h = Harness::new();
    removed_row(&mut h);
    switch_to_delete(&mut h, KeyCode::Right);
    assert_eq!(h.app.modal(), None);
    assert_eq!(
        toast(&h),
        (
            "each rescan now drops removed sessions".into(),
            ToastKind::Info
        )
    );
    assert_eq!(
        config_text(&h).trim_start(),
        "[index]\nremoved = \"delete\"\n"
    );
    h.key(KeyCode::Right);
    assert_eq!(toast(&h).0, "removed sessions are kept from now on");
    assert_eq!(config_text(&h).trim_start(), "");
}

#[test]
fn a_setting_that_cannot_be_saved_drops_nothing() {
    let mut h = harness();
    removed_row(&mut h);
    write_config(&h, "[index\n");
    switch_to_delete(&mut h, KeyCode::Right);
    h.key(KeyCode::Enter);
    let (text, kind) = toast(&h);
    assert!(text.starts_with("couldn't save config · "), "{text}");
    assert_eq!(kind, ToastKind::Warn);
    assert!(selected_row(&mut h).contains("◂ keep ▸"));
    h.key(KeyCode::Char('S'));
    assert!(h.screen().contains("⊘ 3 removed sessions kept"));
}

fn write_config(h: &Harness, text: &str) {
    fs::write(h.aigrep_home.path().join("config.toml"), text).unwrap();
}

#[test]
fn a_rescan_that_applies_a_hand_edited_delete_says_how_many_it_dropped() {
    let mut h = harness();
    sources(&mut h);
    write_config(&h, "[index]\nremoved = \"delete\"\n");
    h.key(KeyCode::Enter);
    h.draw();
    h.app.tick();
    insta::assert_snapshot!(h.screen());
    assert_eq!(
        toast(&h),
        (
            "config.toml: removed = \"delete\" · dropped 3 removed sessions".into(),
            ToastKind::Info
        )
    );
}

#[test]
fn a_cleanup_before_the_rescan_that_applies_a_hand_edited_delete_says_so() {
    let mut h = harness();
    sources(&mut h);
    write_config(&h, "[index]\nremoved = \"delete\"\n");
    h.key(KeyCode::Char('D'));
    assert!(h
        .screen()
        .contains("removed stays \"delete\" · each rescan drops newly removed sessions too."));
}

#[test]
fn saving_another_setting_never_writes_back_a_stale_removed() {
    let mut h = harness();
    h.search("wallabyte");
    write_config(&h, "[index]\nremoved = \"delete\"\n");
    h.key(KeyCode::Char('t'));
    assert!(config_text(&h).contains("removed = \"delete\""));
    write_config(&h, "");
    h.key(KeyCode::Char('t'));
    assert!(!config_text(&h).contains("removed"));
}

/// The session count in the header.
fn sessions(h: &mut Harness) -> usize {
    let header = h.row(0);
    let count = regex::Regex::new(r"(\d+) sessions?").unwrap();
    count.captures(&header).map_or(0, |c| c[1].parse().unwrap())
}

/// A live App whose watcher saw a Claude Code session removed.
fn live() -> Harness {
    let mut h = Harness::live();
    assert!(h.tick_until(10, |h| h.app.screen() == Screen::Splash));
    h.key(KeyCode::Esc);
    h.search("rate limit");
    h.key(KeyCode::Char('S'));
    let settled = |h: &mut Harness| {
        h.app.watch() == Watch::Live && h.app.index_fraction() == 1.0 && sessions(h) > 0
    };
    assert!(h.tick_until(10, settled));
    let file = ".claude/projects/-tmp-gone/22222222-2222-4222-8222-222222222222.jsonl";
    fs::remove_file(h.home.path().join(file)).unwrap();
    assert!(
        h.tick_until(20, |h| h.screen().contains("⊘ 1 removed session kept")),
        "never marked removed:\n{}",
        h.screen()
    );
    h
}

#[test]
fn while_watching_a_cancelled_switch_keeps_them_and_a_confirmed_one_drops_them() {
    let mut h = live();
    removed_row(&mut h);
    switch_to_delete(&mut h, KeyCode::Right);
    // A rescan while the modal asks still keeps them.
    add_claude_session(h.home.path(), 7, "/tmp/live", "quokkabyte");
    let before = sessions(&mut h);
    assert!(h.tick_until(20, |h| sessions(h) == before + 1));
    assert!(h.screen().contains("this drops 1 removed session from"));
    h.key(KeyCode::Esc);
    assert!(!config_text(&h).contains("removed"));

    switch_to_delete(&mut h, KeyCode::Right);
    h.key(KeyCode::Enter);
    assert!(h.tick_until(20, |h| h.app.toast().is_some()));
    assert_eq!(
        toast(&h).0,
        "dropped 1 removed session · removed is now \"delete\""
    );
    assert_eq!(sessions(&mut h), before);
}

#[test]
fn while_watching_a_hand_edited_delete_applies_at_the_next_rescan_with_a_toast() {
    let mut h = live();
    write_config(&h, "[index]\nremoved = \"delete\"\n");
    add_claude_session(h.home.path(), 7, "/tmp/live", "quokkabyte");
    assert!(h.tick_until(20, |h| h.app.toast().is_some()));
    assert_eq!(
        toast(&h).0,
        "config.toml: removed = \"delete\" · dropped 1 removed session"
    );
    removed_row(&mut h);
    assert!(selected_row(&mut h).contains("◂ delete ▸"));
}

#[test]
fn switching_to_delete_asks_about_sessions_no_rescan_has_marked_yet() {
    let mut h = Harness::new();
    fs::remove_file(h.home.path().join(CDX)).unwrap();
    removed_row(&mut h);
    switch_to_delete(&mut h, KeyCode::Right);
    assert_eq!(h.app.modal(), Some(Modal::Cleanup { setting: true }));
    let screen = h.screen();
    assert!(
        screen.contains("this drops 1 removed session from the index"),
        "{screen}"
    );
    assert!(screen.contains("[enter] drop 1 session "), "{screen}");
    assert_eq!(config_text(&h), "");

    // One more vanishes before the answer: it is dropped too, and counted.
    let other = ".claude/projects/-tmp-gone/22222222-2222-4222-8222-222222222222.jsonl";
    fs::remove_file(h.home.path().join(other)).unwrap();
    h.key(KeyCode::Enter);
    assert_eq!(
        toast(&h).0,
        "dropped 2 removed sessions · removed is now \"delete\""
    );
    h.key(KeyCode::Char('S'));
    assert!(h
        .screen()
        .contains("┤ removed sessions are dropped on rescan ├"));
}

#[test]
fn the_cleanup_modal_says_how_many_harnesses_do_not_fit() {
    let mut h = Harness::with_home(&|home| {
        for code in [
            "agy", "cln", "cnt", "cpc", "cur", "fdr", "grk", "qwn", "vib",
        ] {
            add_fixture(home, code);
        }
    });
    for entry in fs::read_dir(h.home.path()).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            fs::remove_dir_all(path).unwrap();
        }
    }
    removed_row(&mut h);
    switch_to_delete(&mut h, KeyCode::Right);
    insta::assert_snapshot!(stable_screen(&mut h));
}

#[cfg(unix)]
#[test]
fn switching_to_delete_leaves_sessions_whose_store_cannot_be_read() {
    use std::os::unix::fs::PermissionsExt;
    let mut h = Harness::new();
    let codex = h.home.path().join(".codex/sessions");
    let chmod = |mode| fs::set_permissions(&codex, fs::Permissions::from_mode(mode)).unwrap();
    chmod(0);
    removed_row(&mut h);
    switch_to_delete(&mut h, KeyCode::Right);
    chmod(0o755);
    assert_eq!(h.app.modal(), None);
    assert_eq!(toast(&h).0, "each rescan now drops removed sessions");
}
