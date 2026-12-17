//! Seam 2: the "enter does" setting (`[actions] on_enter`) and what `enter` on a hit returns
//! with each value. `cd` (the default) is covered by `cd_on_exit.rs`.

mod common;

use std::path::PathBuf;

use aigrep::app::{Control, Effect, ToastKind};
use aigrep_core::config::{Config, OnEnter};
use common::{config_text, selected_row, Harness};
use ratatui::crossterm::event::KeyCode;

/// Settings, opened from Start, with the "enter does" row selected.
fn enter_does_row() -> Harness {
    let mut h = Harness::new();
    h.key(KeyCode::Esc); // leave typing: single keys act
    h.key(KeyCode::Char('s'));
    for _ in 0..60 {
        if selected_row(&mut h).contains("enter does") {
            return h;
        }
        h.key(KeyCode::Down);
    }
    panic!("no \"enter does\" row:\n{}", h.screen());
}

/// A search for "rate limit" with `on_enter` set (its first hit is in `/tmp/demo`).
fn rate_limit(on_enter: OnEnter) -> Harness {
    let mut config = Config::default();
    config.actions.on_enter = on_enter;
    let mut h = Harness::with_config(config);
    h.search("rate limit");
    h
}

fn toast(h: &Harness) -> (String, ToastKind) {
    let t = h.app.toast().expect("a toast");
    (t.text.clone(), t.kind)
}

#[test]
fn the_enter_does_row_steps_through_cd_copy_and_print_and_saves_on_enter() {
    let mut h = enter_does_row();
    assert!(selected_row(&mut h).contains("◂ cd on exit ▸"));
    assert!(!config_text(&h).contains("on_enter"));

    h.key(KeyCode::Right);
    assert!(selected_row(&mut h).contains("◂ copy path ▸"));
    assert!(config_text(&h).contains("[actions]\non_enter = \"copy\""));

    h.key(KeyCode::Enter);
    assert!(selected_row(&mut h).contains("◂ print path ▸"));
    assert!(config_text(&h).contains("on_enter = \"print\""));

    h.key(KeyCode::Right);
    assert!(selected_row(&mut h).contains("◂ cd on exit ▸"));
    assert!(!config_text(&h).contains("on_enter"));

    h.key(KeyCode::Left);
    assert!(selected_row(&mut h).contains("◂ print path ▸"));
}

#[test]
fn copy_path_copies_the_project_and_stays_open_with_a_toast() {
    let mut h = rate_limit(OnEnter::Copy);
    assert_eq!(h.key(KeyCode::Enter), Control::Continue);
    assert_eq!(h.app.take_effects(), vec![Effect::Copy("/tmp/demo".into())]);
    assert_eq!(toast(&h), ("copied /tmp/demo".into(), ToastKind::Good));
    assert_eq!(h.app.modal(), None);
    assert_eq!(h.app.exit_effects(), vec![]);
}

#[test]
fn print_path_exits_and_prints_the_project() {
    let mut h = rate_limit(OnEnter::Print);
    assert_eq!(h.key(KeyCode::Enter), Control::Quit);
    assert_eq!(h.app.take_effects(), vec![]);
    assert_eq!(
        h.app.exit_effects(),
        vec![Effect::Print(PathBuf::from("/tmp/demo"))]
    );
}

#[test]
fn print_path_from_the_reader_exits_too() {
    let mut h = rate_limit(OnEnter::Print);
    h.key(KeyCode::Char('v'));
    assert_eq!(h.key(KeyCode::Enter), Control::Quit);
    assert_eq!(
        h.app.exit_effects(),
        vec![Effect::Print(PathBuf::from("/tmp/demo"))]
    );
}
