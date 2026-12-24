//! Seam 2: removed sessions in the TUI: their mark in every layout and the reader, resume and
//! reveal off, the `removed:` facet, and their counts.

mod common;

use aigrep::app::{Modal, Screen, ToastKind};
use aigrep::config::{Config, Removed};
use common::Harness;
use ratatui::crossterm::event::KeyCode;

/// Claude Code's session 22222222, in the deleted folder /tmp/gone.
const ORPHANED: &str = ".claude/projects/-tmp-gone/22222222-2222-4222-8222-222222222222.jsonl";
/// Claude Code's session 11111111, in /tmp/demo.
const DEMO: &str = ".claude/projects/-tmp-demo/11111111-1111-4111-8111-111111111111.jsonl";
/// The `secrets` fixture's session, in /tmp/vault.
const VAULT: &str = ".claude/projects/-tmp-vault/55555555-5555-4555-8555-555555555555.jsonl";

const MARK: &str = "⊘ removed";

fn without(gone: &[&str]) -> Harness {
    Harness::with_removed(Config::default(), &|_| {}, gone)
}

/// Results for "rate limit" with session 11111111, the first hit's, removed.
fn results() -> Harness {
    let mut h = without(&[DEMO]);
    h.search("rate limit");
    h
}

/// The first row showing `text`.
fn row(h: &mut Harness, text: &str) -> String {
    let (_, y) = h
        .find(text)
        .unwrap_or_else(|| panic!("no `{text}`:\n{}", h.screen()));
    h.row(y)
}

fn toast(h: &Harness) -> (String, ToastKind) {
    let t = h.app.toast().expect("a toast");
    (t.text.clone(), t.kind)
}

#[test]
fn results_mark_a_removed_session_in_its_row_and_the_context_strip() {
    let mut h = results();
    let screen = h.screen();
    let session = row(&mut h, "/tmp/demo");
    assert!(session.contains("⊘ removed  3 hits"), "{session}");
    assert!(
        !session.contains("11111111"),
        "the mark takes the id's place"
    );
    let strip = row(&mut h, "context ±3");
    assert!(strip.contains("/10 ⊘ removed"), "{strip}");
    let (x, y) = h.find(MARK).unwrap();
    let warn = h.app.palette().warn;
    assert_eq!(h.draw()[(x, y)].fg, warn);
    insta::assert_snapshot!(screen);
}

#[test]
fn an_orphaned_removed_session_shows_both_marks() {
    let mut h = without(&[ORPHANED]);
    h.search("rate limit");
    let session = row(&mut h, "✗ folder deleted");
    assert!(
        session.contains("✗ folder deleted ⊘ removed  1 hit"),
        "{session}"
    );
}

#[test]
fn split_marks_a_removed_session_on_its_live_transcript() {
    let mut h = results();
    h.key(KeyCode::Char('2'));
    let title = row(&mut h, "Transcript · live");
    assert!(title.contains("┤ ⊘ removed ├"), "{title}");
    // At its narrowest the pane still shows the mark, whole.
    h.resize(106, 40);
    let title = row(&mut h, "┤ Transcript");
    assert!(title.contains("┤ Transcript ├"), "{title}");
    assert!(title.contains("┤ ⊘ removed ├"), "{title}");
}

#[test]
fn tree_marks_a_removed_session_and_says_why_it_cannot_resume() {
    let mut h = results();
    h.key(KeyCode::Char('3'));
    let session = row(&mut h, "11111111");
    assert!(session.contains("⊘ removed  3 hits"), "{session}");
    let screen = h.screen();
    assert!(
        screen.contains("resume: removed from its store"),
        "{screen}"
    );
}

#[test]
fn timeline_marks_the_selected_session_even_on_a_narrow_terminal() {
    let mut h = without(&[DEMO]);
    h.search("rate limit removed:yes");
    h.key(KeyCode::Char('4'));
    let header = row(&mut h, "11111111");
    assert!(header.contains("11111111  ⊘ removed"), "{header}");
    h.resize(80, 24);
    assert!(h.screen().contains(MARK), "{}", h.screen());
}

#[test]
fn the_reader_marks_a_removed_session_and_says_what_is_off() {
    let mut h = results();
    h.key(KeyCode::Char('v'));
    assert_eq!(h.app.screen(), Screen::Reader);
    let screen = h.screen();
    assert!(screen.contains(" min  ⊘ removed"), "{screen}");
    assert!(
        screen.contains("10 messages  ·  resume and reveal: n/a — removed from its store"),
        "{screen}"
    );
    insta::assert_snapshot!(screen);
    // Neither the reason nor a turned-off hint costs the way out.
    let hints = h.row(37);
    assert!(hints.contains("x export  ·  esc back"), "{hints}");
    h.resize(180, 40);
    let hints = h.row(37);
    assert!(
        hints.contains("R reveal  ·  r resume  ·  esc back"),
        "{hints}"
    );
    // The hints say it too, where they have the room.
    h.resize(230, 40);
    let screen = h.screen();
    let hints = "R reveal (removed from its store)  ·  r resume (removed from its store)";
    assert!(screen.contains(hints), "{screen}");
}

#[test]
fn resume_is_off_with_the_reason() {
    let mut h = results();
    h.resize(170, 40);
    let hints = h.row(37);
    assert!(
        hints.contains("r resume  ·  e editor  ·  v read"),
        "{hints}"
    );
    h.resize(200, 40);
    assert!(h.screen().contains("r resume (removed from its store)"));
    h.key(KeyCode::Char('r'));
    assert_eq!(h.app.modal(), None);
    assert_eq!(
        toast(&h),
        (
            "Claude Code can't resume this session · removed from its store".into(),
            ToastKind::Warn
        )
    );
}

#[test]
fn an_orphaned_removed_session_cannot_resume_in_the_home_either() {
    let mut h = without(&[ORPHANED]);
    h.search("rate limit removed:yes");
    h.key(KeyCode::Char('r'));
    assert_eq!(h.app.modal(), Some(Modal::Orphan));
    let screen = h.screen();
    assert!(
        screen.contains("resume: removed from its store"),
        "{screen}"
    );
}

const CANT_REVEAL: &str =
    "can't reveal this secret · removed from its store, and the index only has it redacted";

#[test]
fn reveal_is_off_with_the_reason() {
    let mut h = Harness::with_removed(Config::default(), &common::add_secrets, &[VAULT]);
    h.search("planted token");
    h.key(KeyCode::Char('R'));
    assert_eq!(h.app.modal(), None);
    assert_eq!(toast(&h), (CANT_REVEAL.into(), ToastKind::Warn));

    let mut h = results();
    h.key(KeyCode::Char('R'));
    assert_eq!(
        toast(&h),
        ("nothing redacted in this session".into(), ToastKind::Info)
    );
}

#[test]
fn with_redaction_off_a_removed_session_still_says_why_its_secrets_stay_hidden() {
    let mut config = Config::default();
    config.privacy.redact = false;
    let mut h = Harness::with_removed(config, &common::add_secrets, &[VAULT]);
    h.search("planted token");
    h.key(KeyCode::Char('v'));
    h.key(KeyCode::Char('R'));
    assert_eq!(toast(&h), (CANT_REVEAL.into(), ToastKind::Warn));
}

#[test]
fn a_truncated_message_of_a_removed_session_offers_no_reveal() {
    let long = "word ".repeat(100_000);
    let path = ".claude/projects/-tmp-long/00000007-0000-4000-8000-000000000000.jsonl";
    let mut h = Harness::with_removed(
        Config::default(),
        &|home| common::add_claude_session(home, 7, "/tmp/long", &format!("endless {long}")),
        &[path],
    );
    h.search("endless");
    h.key(KeyCode::Char('v'));
    for _ in 0..400 {
        h.key(KeyCode::PageDown);
    }
    let screen = h.screen();
    assert!(screen.contains("… truncated"), "{screen}");
    assert!(!screen.contains("R reveals full"), "{screen}");
    h.key(KeyCode::Char('R'));
    assert_eq!(h.app.modal(), None);
    let (text, kind) = toast(&h);
    assert_eq!(
        text,
        "can't reveal the full text · removed from its store, and the index only has it truncated"
    );
    assert_eq!(kind, ToastKind::Warn);
}

#[test]
fn an_open_reader_marks_its_session_once_a_rescan_finds_it_removed() {
    let mut h = Harness::live();
    assert!(h.tick_until(20, |h| h.app.screen() == Screen::Start
        && h.screen().contains("13 sessions")));
    h.search("rate limit");
    h.key(KeyCode::Char('v'));
    assert!(!h.screen().contains(MARK));
    std::fs::remove_file(h.home.path().join(DEMO)).unwrap();
    assert!(
        h.tick_until(20, |h| h.screen().contains(MARK)),
        "{}",
        h.screen()
    );
}

// ---------- the removed: facet ----------

#[test]
fn typing_a_facet_shows_its_values_in_the_search_box() {
    let mut h = results();
    h.key(KeyCode::Char('/'));
    let editing = "enter run · tab mode";
    assert!(h.screen().contains(editing));
    h.chars(" re");
    let hint = "removed:  yes only removed sessions · no leave them out";
    assert!(h.screen().contains(hint), "{}", h.screen());
    h.chars("moved:");
    assert!(h.screen().contains(hint));
    let (x, y) = h.find(hint).unwrap();
    let p = h.app.palette();
    let buf = h.draw();
    assert_eq!(buf[(x, y)].fg, p.accent);
    assert_eq!(buf[(x + 10, y)].fg, p.dim);
    h.chars("yes ");
    assert!(h.screen().contains(editing), "the facet is complete");
}

#[test]
fn every_facet_shows_its_values_while_it_is_typed() {
    for (typed, hint) in [
        ("harn", "harness:  cla · cdx · cur · … (3-letter codes)"),
        ("-role:", "role:  user · agent · tool · shell · diff · code"),
        ("after:7", "after:  7d · 2w · 3m · 2026-12-01"),
        ("BEFORE:", "before:  7d · 2w · 3m · 2026-12-01"),
        ("limit project:", "project:  any part of the folder"),
        ("branch:x", "branch:  any part of the name"),
        ("mo", "model:  any part of the name"),
    ] {
        let mut h = Harness::new();
        h.chars(typed);
        assert!(h.screen().contains(hint), "{typed}\n{}", h.screen());
    }
    for typed in ["r", "colour:", "limit", "role:user "] {
        let mut h = Harness::new();
        h.chars(typed);
        let line = row(&mut h, "facets");
        assert!(line.contains("harness:cla,cdx"), "{typed}: {line}");
    }
}

#[test]
fn the_start_screen_and_help_list_the_removed_facet() {
    let mut h = Harness::new();
    assert!(row(&mut h, "facets").contains("-harness:cur   removed:no"));
    h.key(KeyCode::Esc);
    h.key(KeyCode::Char('?'));
    let screen = h.screen();
    assert!(
        screen.contains("project · branch · model · removed"),
        "{screen}"
    );
    assert!(
        screen.contains("removed:   yes only removed · no leaves out"),
        "{screen}"
    );
}

#[test]
fn the_facet_cheat_line_fits_a_narrow_terminal() {
    let mut h = Harness::sized(Config::default(), 80, 24);
    let line = row(&mut h, "harness:cla,cdx");
    assert!(line.contains("facets  harness:cla,cdx"), "{line}");
}

// ---------- counts ----------

/// The Index block's `removed` row.
fn index_row(h: &mut Harness) -> String {
    h.search("rate limit");
    let screen = h.screen();
    screen
        .lines()
        .find(|l| l.contains("│  removed   "))
        .unwrap_or_else(|| panic!("no removed row:\n{screen}"))
        .to_string()
}

#[test]
fn the_index_block_counts_removed_sessions() {
    let kept = index_row(&mut without(&[DEMO, ORPHANED]));
    assert!(kept.contains("removed   ⊘ 2 kept"), "{kept}");
    let none = index_row(&mut Harness::new());
    assert!(none.contains("removed   none"), "{none}");
    let mut config = Config::default();
    config.index.removed = Removed::Delete;
    let delete = index_row(&mut Harness::with_removed(config, &|_| {}, &[DEMO]));
    assert!(delete.contains("removed   dropped on rescan"), "{delete}");
}

#[test]
fn sources_count_a_harness_s_removed_sessions() {
    let mut h = results();
    h.key(KeyCode::Char('S'));
    let screen = h.screen();
    assert!(
        screen.contains(
            "removed   ⊘ 1 session Claude Code no longer keeps · still searchable and readable"
        ),
        "{screen}"
    );
    insta::assert_snapshot!(screen);
}

/// The removed counts of the Index block, the Sources title bar and Claude Code's detail line.
fn counts(h: &mut Harness) -> [bool; 3] {
    let index = h.screen().contains("removed   ⊘ 1 kept");
    h.key(KeyCode::Char('S'));
    let screen = h.screen();
    [
        index,
        screen.contains("⊘ 1 removed session kept · D clean up"),
        screen.contains("removed   ⊘ 1 session Claude Code no longer keeps"),
    ]
}

#[test]
fn every_count_agrees_even_on_a_hidden_subagent_session_and_after_a_cleanup() {
    let subagent = ".claude/projects/-tmp-demo/11111111-1111-4111-8111-111111111111/\
                    subagents/agent-a1b2c3.jsonl";
    let mut config = Config::default();
    config.index.subagents = false;
    let mut h = Harness::with_removed(config, &|_| {}, &[subagent]);
    h.search("rate limit");
    assert_eq!(counts(&mut h), [true; 3], "{}", h.screen());

    h.key(KeyCode::Char('D'));
    h.key(KeyCode::Enter);
    let screen = h.screen();
    assert!(screen.contains("┤ no removed sessions ├"), "{screen}");
    assert!(!screen.contains("no longer keeps"), "{screen}");
}

#[test]
fn sources_count_a_session_removed_while_they_are_open() {
    let mut h = Harness::live();
    assert!(h.tick_until(20, |h| h.app.screen() == Screen::Start
        && h.screen().contains("13 sessions")));
    h.shortcut('S');
    assert!(h.screen().contains("no removed sessions"));
    std::fs::remove_file(h.home.path().join(DEMO)).unwrap();
    let counted = h.tick_until(20, |h| {
        let screen = h.screen();
        screen.contains("⊘ 1 removed session kept")
            && screen.contains("⊘ 1 session Claude Code no longer keeps")
    });
    assert!(counted, "{}", h.screen());
}

#[test]
fn sources_show_the_removed_sessions_of_a_harness_whose_store_is_gone() {
    let mut h = without(&[
        "code/shop/.aider.chat.history.md",
        "code/scratch/.aider.chat.history.md",
        "code/clients/acme/notes/.aider.chat.history.md",
        ".cache/old/.aider.chat.history.md",
    ]);
    h.search("removed:yes");
    h.key(KeyCode::Char('S'));
    let (_, y) = h.find("Aider").unwrap();
    h.click(40, y);
    let aider = h.row(y);
    assert!(aider.contains("not found"), "{aider}");
    let screen = h.screen();
    let detail = row(&mut h, "Aider no longer keeps");
    let count = detail.split_whitespace().skip_while(|w| *w != "⊘").nth(1);
    let count = count.unwrap_or_else(|| panic!("{screen}"));
    assert_ne!(count, "0");
    assert!(aider.contains(&format!(" {count} ")), "{aider}");
    assert!(
        screen.contains("store not found on this machine"),
        "{screen}"
    );
}
