//! Seam 2: the Sources screen (`i`).

mod common;

use aigrep::app::{Screen, ToastKind, Watch};
use aigrep_core::adapters::registry;
use common::Harness;
use ratatui::crossterm::event::KeyCode;

fn sources() -> Harness {
    let mut h = Harness::new();
    h.search("rate limit");
    h.key(KeyCode::Char('S'));
    h
}

/// Presses `↓`/`j` until the row of `name` is selected.
fn select(h: &mut Harness, name: &str, key: KeyCode) {
    for _ in 0..registry().len() {
        let (_, y) = h.find(name).unwrap();
        if h.row(y).contains('▌') {
            return;
        }
        h.key(key);
    }
    panic!("{name} never selected");
}

#[test]
fn sources_screen() {
    let mut h = sources();
    assert_eq!(h.app.screen(), Screen::Sources);
    let screen = h.screen();
    let title = format!("Sources · {} harness adapters · 4 found", registry().len());
    assert!(screen.contains(&title), "{screen}");
    assert!(screen.contains("◫ Sources"));
    assert!(screen.contains("enter reindex"));
    insta::assert_snapshot!(screen);
}

#[test]
fn every_registered_harness_has_a_row() {
    let mut h = sources();
    for a in registry() {
        assert!(h.find(a.info().name).is_some(), "{} missing", a.info().name);
    }
}

#[test]
fn not_found_rows_are_faint_with_blended_chips() {
    let mut h = sources();
    let p = h.app.palette();
    let (x, y) = h.find("Copilot CLI").unwrap();
    let row = h.row(y);
    assert!(row.contains("not found"), "{row}");
    let buf = h.draw();
    assert_eq!(buf[(x, y)].fg, p.faint);
    let (_, chip_bg) = p.chip(aigrep_core::HarnessId::Cpc);
    let (cx, _) = h.find(" cpc ").unwrap();
    let cell = &h.draw()[(cx, y)];
    assert_ne!(cell.bg, chip_bg, "chip is blended toward the background");
    assert_eq!(cell.bg, p.dim_toward_bg(chip_bg, 0.55));
}

#[test]
fn adapter_warnings_show_in_the_row_and_the_detail_block() {
    let mut h = sources();
    let (_, y) = h.find("Claude Code").unwrap();
    assert!(h.row(y).contains("⚠ adapter"));
    let screen = h.screen();
    assert!(
        screen.contains("warning   1 unreadable record · first: line 21"),
        "{screen}"
    );
}

#[test]
fn arrows_move_the_selection_and_the_detail_follows() {
    let mut h = sources();
    select(&mut h, "Copilot CLI", KeyCode::Char('j'));
    let screen = h.screen();
    assert!(
        screen.contains("$ copilot --resume <session-id>"),
        "{screen}"
    );
    assert!(
        screen.contains("store not found on this machine"),
        "{screen}"
    );
    select(&mut h, "Claude Code", KeyCode::Char('k'));
    assert!(h.screen().contains("$ claude --resume <session-id>"));
}

#[test]
fn clicking_a_row_selects_it() {
    let mut h = sources();
    let (_, y) = h.find("opencode").unwrap();
    h.click(40, y);
    assert!(h.screen().contains("$ opencode --session <session-id>"));
}

#[test]
fn enter_reindexes_the_selected_harness() {
    let mut h = sources();
    h.key(KeyCode::Enter);
    let (_, y) = h.find("Claude Code").unwrap();
    assert!(h.row(y).contains("indexing"), "{}", h.row(y));
    h.app.tick();
    let toast = h.app.toast().expect("a toast");
    assert_eq!(toast.text, "Claude Code reindexed · 3 sessions");
    assert_eq!(toast.kind, ToastKind::Good);
    assert!(h.row(y).contains("⚠ adapter"));
}

#[test]
fn enter_on_a_missing_harness_says_so() {
    let mut h = sources();
    select(&mut h, "Copilot CLI", KeyCode::Down);
    h.key(KeyCode::Enter);
    h.draw();
    h.app.tick();
    let toast = h.app.toast().expect("a toast");
    assert_eq!(toast.text, "Copilot CLI not found · nothing to index");
    assert_eq!(toast.kind, ToastKind::Warn);
}

#[test]
fn watching_reads_faint_when_the_watcher_fell_back_to_polling() {
    let mut h = sources();
    h.app.set_watch(Watch::Live);
    let p = h.app.palette();
    let (x, y) = h.find("up to date · watched for new sessions").unwrap();
    assert_eq!(h.draw()[(x, y)].fg, p.fg);
    h.app.set_watch(Watch::Polling);
    let (x, y) = h
        .find("up to date · watching failed · polling every 30 s")
        .unwrap();
    assert_eq!(h.draw()[(x, y)].fg, p.faint);
}

#[test]
fn esc_and_shift_s_go_back_to_the_layout() {
    let mut h = sources();
    h.key(KeyCode::Esc);
    assert_eq!(h.app.screen(), Screen::Results);
    h.key(KeyCode::Char('S'));
    h.key(KeyCode::Char('S'));
    assert_eq!(h.app.screen(), Screen::Results);
}

#[test]
fn shift_s_on_start_opens_sources() {
    let mut h = Harness::new();
    h.key(KeyCode::Esc); // leave typing: single keys act
    h.key(KeyCode::Char('S'));
    assert_eq!(h.app.screen(), Screen::Sources);
    h.key(KeyCode::Esc);
    assert_eq!(h.app.screen(), Screen::Results);
}

#[test]
fn sources_fit_the_smallest_terminal() {
    let mut h = sources();
    h.resize(80, 24);
    let screen = h.screen();
    assert!(screen.contains("Claude Code"), "{screen}");
    assert!(screen.contains("⚠ adapter"), "{screen}");
    insta::assert_snapshot!(screen);
}
