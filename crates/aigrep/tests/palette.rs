//! The command palette (`:` or `` ` ``), `H` back to the start screen, and the footer's
//! clickable `1–4 layout` and `: commands` buttons.

mod common;

use aigrep::app::{Modal, Screen};
use common::Harness;
use ratatui::crossterm::event::KeyCode;

#[test]
fn colon_opens_the_palette_with_every_command() {
    let mut h = Harness::new();
    h.search("rate limit");
    h.key(KeyCode::Char(':'));
    assert_eq!(h.app.modal(), Some(Modal::Palette));
    let screen = h.screen();
    assert!(screen.contains("Command Palette"));
    assert!(screen.contains("17 commands"));
    assert!(screen.contains("Open Sources"));
    insta::assert_snapshot!(screen);
}

#[test]
fn backtick_opens_the_palette_too_and_colon_closes_it() {
    let mut h = Harness::new();
    h.search("rate limit");
    h.key(KeyCode::Char('`'));
    assert_eq!(h.app.modal(), Some(Modal::Palette));
    h.key(KeyCode::Char(':'));
    assert_eq!(h.app.modal(), None);
}

#[test]
fn typing_filters_and_enter_runs_the_selected_command() {
    let mut h = Harness::new();
    h.search("rate limit");
    h.key(KeyCode::Char(':'));
    h.chars("tree");
    let screen = h.screen();
    assert!(screen.contains("1 commands"), "{screen}");
    assert!(screen.contains("Layout: Tree"));
    h.key(KeyCode::Enter);
    assert_eq!(h.app.modal(), None);
    assert_eq!(h.app.screen(), Screen::Tree);
}

#[test]
fn arrows_move_the_selection_and_backspace_widens_the_filter() {
    let mut h = Harness::new();
    h.search("rate limit");
    h.key(KeyCode::Char(':'));
    h.chars("layout");
    h.key(KeyCode::Down);
    h.key(KeyCode::Enter);
    assert_eq!(h.app.screen(), Screen::Split);

    h.key(KeyCode::Char(':'));
    h.chars("zzz");
    assert!(h.screen().contains("no command matches"));
    for _ in 0..3 {
        h.key(KeyCode::Backspace);
    }
    assert!(h.screen().contains("17 commands"));
    h.key(KeyCode::Esc);
    assert_eq!(h.app.modal(), None);
}

#[test]
fn a_palette_row_runs_when_clicked() {
    let mut h = Harness::new();
    h.search("rate limit");
    h.key(KeyCode::Char(':'));
    h.click_text("Open Sources");
    assert_eq!(h.app.modal(), None);
    assert_eq!(h.app.screen(), Screen::Sources);
}

#[test]
fn colon_types_into_the_query_while_it_has_focus() {
    let mut h = Harness::new();
    h.search("rate limit");
    h.key(KeyCode::Char('/'));
    h.key(KeyCode::Char(':'));
    assert_eq!(h.app.modal(), None);
    assert_eq!(h.app.query(), "rate limit:");
}

#[test]
fn colon_on_the_start_screen_types_and_opens_the_palette_only_after_esc() {
    let mut h = Harness::new();
    h.chars("harness:");
    assert_eq!(h.app.modal(), None);
    assert_eq!(h.app.query(), "harness:");
    h.key(KeyCode::Esc);
    h.key(KeyCode::Char(':'));
    assert_eq!(h.app.modal(), Some(Modal::Palette));
}

#[test]
fn shift_h_goes_back_to_the_start_screen() {
    let mut h = Harness::new();
    h.search("rate limit");
    h.key(KeyCode::Char('3'));
    h.key(KeyCode::Char('H'));
    assert_eq!(h.app.screen(), Screen::Start);
}

#[test]
fn the_footer_buttons_open_the_palette_and_cycle_the_layouts() {
    let mut h = Harness::new();
    h.search("rate limit");
    let screen = h.screen();
    assert!(screen.contains(": commands"));
    assert!(screen.contains("1–4 layout"));
    h.click_text(": commands");
    assert_eq!(h.app.modal(), Some(Modal::Palette));
    h.key(KeyCode::Esc);
    for want in [
        Screen::Split,
        Screen::Tree,
        Screen::Timeline,
        Screen::Results,
    ] {
        h.click_text("1–4 layout");
        assert_eq!(h.app.screen(), want);
    }
}

#[test]
fn the_layout_button_browses_from_the_start_screen() {
    let mut h = Harness::new();
    h.click_text("1–4 layout");
    assert_eq!(h.app.screen(), Screen::Results);
}

#[test]
fn ctrl_u_clears_the_filter_instead_of_typing_u() {
    let mut h = Harness::new();
    h.search("rate limit");
    h.key(KeyCode::Char(':'));
    h.chars("tree");
    h.ctrl('u');
    assert_eq!(h.app.palette_state().query, "");
    h.ctrl('x');
    assert_eq!(h.app.palette_state().query, "");
}

#[test]
fn search_from_sources_goes_back_and_focuses_the_query() {
    let mut h = Harness::new();
    h.search("rate limit");
    h.key(KeyCode::Char('S'));
    h.key(KeyCode::Char(':'));
    h.chars("search");
    h.key(KeyCode::Enter);
    assert_eq!(h.app.screen(), Screen::Results);
    h.key(KeyCode::Char('x'));
    assert_eq!(h.app.query(), "rate limitx");
}
