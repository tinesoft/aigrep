//! Seam 2: the Settings screen (`s`, the footer's `⚙ s settings`, "Open Settings").

mod common;

use std::fs;

use aigrep::app::{Control, Modal, Screen, ToastKind};
use common::{config_text, selected_row, stable_screen, Harness};
use ratatui::crossterm::event::KeyCode;

/// Settings, opened from the Start screen (no search, so the file holds only what Settings
/// writes).
fn settings() -> Harness {
    let mut h = Harness::new();
    h.key(KeyCode::Esc); // leave typing: single keys act
    h.key(KeyCode::Char('s'));
    h
}

#[test]
fn settings_screen() {
    let mut h = settings();
    assert_eq!(h.app.screen(), Screen::Settings);
    let screen = stable_screen(&mut h);
    assert!(screen.contains("⚙ Settings"), "{screen}");
    assert!(screen.contains("▍ Appearance"), "{screen}");
    assert!(screen.contains("About this setting"), "{screen}");
    // `A accent` doesn't fit before the footer buttons at 132 columns (as in the design).
    assert!(
        screen.contains("↑↓ setting  ·  ←→ change value  ·  enter toggle  ·  esc back  ·  t theme"),
        "{screen}"
    );
    insta::assert_snapshot!(screen);
}

#[test]
fn settings_screen_at_the_bottom_of_the_list() {
    let mut h = settings();
    for _ in 0..60 {
        h.key(KeyCode::Down);
    }
    assert!(selected_row(&mut h).contains("shell hook"));
    // The last row the file holds: the preview scrolls to its `[actions]` line.
    h.key(KeyCode::Up);
    assert!(selected_row(&mut h).contains("enter does"));
    let screen = stable_screen(&mut h);
    assert!(screen.contains('▲'), "{screen}");
    assert!(screen.contains("[actions]"), "{screen}");
    insta::assert_snapshot!(screen);
}

#[test]
fn s_opens_settings_from_every_layout_and_esc_or_s_goes_back() {
    let mut h = Harness::new();
    h.search("rate limit");
    for (layout, screen) in [
        ('1', Screen::Results),
        ('2', Screen::Split),
        ('3', Screen::Tree),
        ('4', Screen::Timeline),
    ] {
        h.key(KeyCode::Char(layout));
        h.key(KeyCode::Char('s'));
        assert_eq!(h.app.screen(), Screen::Settings);
        h.key(KeyCode::Esc);
        assert_eq!(h.app.screen(), screen);
        h.key(KeyCode::Char('s'));
        h.key(KeyCode::Char('s'));
        assert_eq!(h.app.screen(), screen);
    }
}

#[test]
fn s_opens_settings_from_the_reader_and_sources_and_returns_there() {
    let mut h = Harness::new();
    h.search("rate limit");
    h.key(KeyCode::Char('v'));
    assert_eq!(h.app.screen(), Screen::Reader);
    h.key(KeyCode::Char('s'));
    assert_eq!(h.app.screen(), Screen::Settings);
    h.key(KeyCode::Esc);
    assert_eq!(h.app.screen(), Screen::Reader);

    h.key(KeyCode::Esc);
    h.key(KeyCode::Char('S'));
    h.key(KeyCode::Char('s'));
    assert_eq!(h.app.screen(), Screen::Settings);
    h.key(KeyCode::Char('s'));
    assert_eq!(h.app.screen(), Screen::Sources);
}

#[test]
fn s_on_the_start_screen_types_and_opens_settings_only_after_esc() {
    let mut h = Harness::new();
    h.chars("rs");
    assert_eq!(h.app.screen(), Screen::Start);
    assert_eq!(h.app.query(), "rs");

    h.key(KeyCode::Esc);
    h.key(KeyCode::Char('s'));
    assert_eq!(h.app.screen(), Screen::Settings);
    h.key(KeyCode::Esc);
    assert_eq!(h.app.screen(), Screen::Start);
    // back on Start: typing again
    h.chars("s");
    assert_eq!(h.app.query(), "rss");
}

#[test]
fn s_typed_into_a_focused_query_stays_a_letter() {
    let mut h = Harness::new();
    h.search("rate limit");
    h.key(KeyCode::Char('/'));
    h.key(KeyCode::Char('s'));
    assert_eq!(h.app.screen(), Screen::Results);
    assert_eq!(h.app.query(), "rate limits");
}

#[test]
fn slash_leaves_settings_and_focuses_the_query() {
    let mut h = Harness::new();
    h.search("rate limit");
    h.key(KeyCode::Char('3'));
    h.key(KeyCode::Char('s'));
    h.key(KeyCode::Char('/'));
    assert_eq!(h.app.screen(), Screen::Tree);
    h.key(KeyCode::Char('x'));
    assert_eq!(h.app.query(), "rate limitx");
}

#[test]
fn the_footer_button_opens_settings_and_is_highlighted_while_open() {
    let mut h = Harness::new();
    h.search("rate limit");
    let (x, y) = h.find("⚙ s settings").expect("footer button");
    let p = h.app.palette();
    assert_eq!(h.draw()[(x + 4, y)].fg, p.dim);
    h.click_text("⚙ s settings");
    assert_eq!(h.app.screen(), Screen::Settings);
    let buf = h.draw();
    assert_eq!(buf[(x, y)].fg, p.accent);
    assert_eq!(buf[(x + 4, y)].fg, p.accent);
    h.click_text("⚙ s settings");
    assert_eq!(h.app.screen(), Screen::Results);
}

#[test]
fn the_footer_keeps_the_layout_and_commands_buttons_left_of_settings() {
    let mut h = Harness::new();
    h.search("rate limit");
    let (sx, y) = h.find("⚙ s settings").unwrap();
    let (cx, cy) = h.find(": commands").unwrap();
    let (lx, ly) = h.find("1–4 layout").unwrap();
    assert_eq!((y, cy, ly), (37, 37, 37));
    assert_eq!(
        (sx, cx, lx),
        (common::W - 25, common::W - 38, common::W - 51)
    );
}

#[test]
fn the_palette_opens_settings() {
    let mut h = Harness::new();
    h.search("rate limit");
    h.key(KeyCode::Char(':'));
    h.chars("set");
    assert!(h.screen().contains("Open Settings"));
    h.key(KeyCode::Enter);
    assert_eq!(h.app.screen(), Screen::Settings);
    h.key(KeyCode::Char(':'));
    h.chars("set");
    h.key(KeyCode::Enter);
    assert_eq!(h.app.screen(), Screen::Settings);
}

#[test]
fn the_global_keys_work_from_settings() {
    let mut h = settings();
    h.key(KeyCode::Char('2'));
    assert_eq!(h.app.screen(), Screen::Split);

    h.key(KeyCode::Char('s'));
    h.key(KeyCode::Char('S'));
    assert_eq!(h.app.screen(), Screen::Sources);

    h.key(KeyCode::Char('s'));
    h.key(KeyCode::Char('?'));
    assert_eq!(h.app.modal(), Some(Modal::Help));
    let help = h.screen();
    assert!(help.contains("s          settings"), "{help}");
    h.key(KeyCode::Esc);

    h.key(KeyCode::Char(':'));
    assert_eq!(h.app.modal(), Some(Modal::Palette));
    h.key(KeyCode::Esc);

    h.key(KeyCode::Char('q'));
    assert_eq!(h.app.modal(), Some(Modal::Quit));
    h.key(KeyCode::Esc);

    h.key(KeyCode::Char('H'));
    assert_eq!(h.app.screen(), Screen::Start);
}

#[test]
fn arrows_step_the_selected_setting_and_save_it_at_once() {
    let mut h = settings();
    assert!(selected_row(&mut h).contains("theme"));
    assert!(selected_row(&mut h).contains("◂ dark ▸"));

    h.key(KeyCode::Right);
    assert!(selected_row(&mut h).contains("◂ light ▸"));
    assert_eq!(config_text(&h), "[ui]\ntheme = \"light\"\n");
    h.key(KeyCode::Right);
    assert!(selected_row(&mut h).contains("◂ dark ▸"), "wraps round");
    assert_eq!(config_text(&h), "");

    h.key(KeyCode::Char('j'));
    assert!(selected_row(&mut h).contains("accent"));
    h.key(KeyCode::Left);
    assert!(selected_row(&mut h).contains("◂ amber ▸"), "wraps back");
    h.key(KeyCode::Char('h'));
    assert!(selected_row(&mut h).contains("◂ indigo ▸"));
    for key in [KeyCode::Char('l'), KeyCode::Enter, KeyCode::Char(' ')] {
        h.key(key);
    }
    assert!(selected_row(&mut h).contains("◂ indigo ▸"));
    assert_eq!(config_text(&h), "[ui]\naccent = \"indigo\"\n");

    for _ in 0..60 {
        h.key(KeyCode::Down);
    }
    let last = selected_row(&mut h);
    h.key(KeyCode::Down);
    assert_eq!(selected_row(&mut h), last, "stops at the end");
    for _ in 0..60 {
        h.key(KeyCode::Char('k'));
    }
    h.key(KeyCode::Up);
    assert!(selected_row(&mut h).contains("theme"), "stops at the top");
}

#[test]
fn a_click_selects_a_row_and_a_second_click_steps_it() {
    let mut h = settings();
    let (_, y) = h.find("accent   ").expect("accent row");
    h.click(10, y);
    assert!(selected_row(&mut h).contains("◂ teal ▸"));
    h.click(10, y);
    assert!(selected_row(&mut h).contains("◂ indigo ▸"));
    assert_eq!(config_text(&h), "[ui]\naccent = \"indigo\"\n");
}

#[test]
fn t_and_a_update_their_rows() {
    let mut h = settings();
    h.key(KeyCode::Char('t'));
    assert!(selected_row(&mut h).contains("◂ light ▸"));
    h.key(KeyCode::Char('A'));
    let screen = h.screen();
    assert!(
        screen.contains("accent                        indigo"),
        "{screen}"
    );
    assert!(screen.contains("accent = \"indigo\""), "{screen}");
}

#[test]
fn the_about_box_explains_the_selected_setting() {
    let mut h = settings();
    h.key(KeyCode::Down);
    let screen = h.screen();
    assert!(screen.contains("current: teal"), "{screen}");
    assert!(screen.contains("Accent hue for selection"), "{screen}");
}

#[test]
fn the_preview_shows_the_real_path_and_highlights_the_selected_line() {
    let mut h = settings();
    let path = h.aigrep_home.path().join("config.toml");
    let screen = h.screen();
    assert!(screen.contains(&path.display().to_string()), "{screen}");
    assert!(screen.contains("[ui]"), "{screen}");
    let p = h.app.palette();
    let (x, y) = h.find("theme = \"dark\"").unwrap();
    assert_eq!(h.draw()[(x, y)].bg, p.sel);
    let (x, y) = h.find("accent = \"teal\"").unwrap();
    assert_ne!(h.draw()[(x, y)].bg, p.sel);
    assert!(
        screen.contains('▼'),
        "the file runs past the box:\n{screen}"
    );
    assert!(!screen.contains('▲'), "{screen}");
}

#[test]
fn saving_keeps_comments_and_unknown_keys() {
    let mut h = Harness::new();
    let path = h.aigrep_home.path().join("config.toml");
    let hand_written = "# mine\nfuture = 1\n\n[ui]\ntheme = \"dark\"  # night\n";
    fs::write(&path, hand_written).unwrap();
    h.shortcut('s');
    h.key(KeyCode::Right);
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        hand_written.replace("\"dark\"", "\"light\"")
    );
}

#[test]
fn a_file_it_cannot_save_gives_a_warning_and_the_change_still_applies() {
    let mut h = Harness::new();
    let path = h.aigrep_home.path().join("config.toml");
    fs::write(&path, "[ui\n").unwrap();
    h.shortcut('s');
    h.key(KeyCode::Right);
    assert!(selected_row(&mut h).contains("◂ light ▸"));
    let toast = h.app.toast().expect("a toast");
    assert_eq!(toast.kind, ToastKind::Warn);
    assert!(
        toast.text.contains("couldn't save config"),
        "{}",
        toast.text
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), "[ui\n");
    assert_eq!(h.key(KeyCode::Esc), Control::Continue);
}
