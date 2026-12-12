//! Seam 2: copy (`y` `c` `p`), export (`x`) and reveal (`R`), from Results and the reader. The
//! App returns copies and the export file as effects; these tests assert them.

mod common;

use std::path::PathBuf;

use aigrep::app::{Effect, Modal, Screen, ToastKind};
use common::Harness;
use ratatui::crossterm::event::KeyCode;

/// A fake secret planted in `fixtures/secrets` (random; not a real credential).
const PLANTED: &str = "ghp_eJGSSuZoaI0pNbmzNeN6vtVu8JfWJ7pq3wET";

fn toast(h: &Harness) -> (String, ToastKind) {
    let t = h.app.toast().expect("a toast");
    (t.text.clone(), t.kind)
}

fn copies(h: &mut Harness) -> Vec<String> {
    h.app
        .take_effects()
        .into_iter()
        .filter_map(|e| match e {
            Effect::Copy(t) => Some(t),
            _ => None,
        })
        .collect()
}

fn rate_limit() -> Harness {
    let mut h = Harness::new();
    h.search("rate limit");
    h
}

#[test]
fn y_copies_the_project_path() {
    let mut h = rate_limit();
    h.key(KeyCode::Char('y'));
    assert_eq!(copies(&mut h), vec!["/tmp/demo".to_string()]);
    assert_eq!(toast(&h), ("copied /tmp/demo".into(), ToastKind::Good));
}

#[test]
fn c_copies_the_nearest_code_block_after_the_hit() {
    let mut h = rate_limit();
    // The first hit is the opening prompt: no code within four messages.
    h.key(KeyCode::Char('c'));
    assert_eq!(copies(&mut h), Vec::<String>::new());
    assert_eq!(
        toast(&h),
        ("no code block near this hit".into(), ToastKind::Warn)
    );
    h.key(KeyCode::Char('n'));
    h.key(KeyCode::Char('c'));
    assert_eq!(
        copies(&mut h),
        vec!["let delay = backoff(attempt);".to_string()]
    );
    assert_eq!(toast(&h).0, "copied 1 line · rust");
}

#[test]
fn p_copies_the_nearest_prompt_at_or_before_the_hit() {
    let mut h = rate_limit();
    h.key(KeyCode::Char('n'));
    h.key(KeyCode::Char('p'));
    let prompt = "Why does the API client keep failing with a Rate Limit error?";
    assert_eq!(copies(&mut h), vec![prompt.to_string()]);
    assert_eq!(
        toast(&h).0,
        "copied prompt · “Why does the API client keep failing with a Rate Li…”"
    );
}

#[test]
fn copy_actions_work_in_the_reader_at_its_current_hit() {
    let mut h = rate_limit();
    h.key(KeyCode::Char('v'));
    h.key(KeyCode::Char('n'));
    h.key(KeyCode::Char('c'));
    assert_eq!(
        copies(&mut h),
        vec!["let delay = backoff(attempt);".to_string()]
    );
    h.key(KeyCode::Char('y'));
    assert_eq!(copies(&mut h), vec!["/tmp/demo".to_string()]);
}

#[test]
fn over_ssh_copies_go_through_the_terminal_and_say_so() {
    let mut h = Harness::with_vars(&[("SSH_CONNECTION", "10.0.0.2 51234 10.0.0.1 22")]);
    h.search("rate limit");
    h.key(KeyCode::Char('y'));
    assert_eq!(copies(&mut h), vec!["/tmp/demo".to_string()]);
    assert_eq!(toast(&h).0, "copied · via terminal · /tmp/demo");
}

#[test]
fn x_opens_the_export_modal_and_enter_writes_markdown_to_downloads() {
    let mut h = rate_limit();
    h.key(KeyCode::Char('x'));
    assert_eq!(h.app.modal(), Some(Modal::Export));
    let screen = h.screen();
    assert!(
        screen.contains("~/Downloads/2026-11-02 demo cla 11111111.md"),
        "{screen}"
    );
    assert!(screen.contains("preview  ## you · 14:03"), "{screen}");
    insta::assert_snapshot!("export_modal", screen);

    // Turning redaction off warns.
    h.key(KeyCode::Down);
    h.key(KeyCode::Down);
    h.key(KeyCode::Char(' '));
    let screen = h.screen();
    assert!(
        screen.contains("[ ] keep secrets redacted ⚠ secrets will be written in clear text"),
        "{screen}"
    );
    // Clicking an option toggles it back.
    h.click_text("keep secrets redacted");
    assert!(h.screen().contains("[✓] keep secrets redacted"));

    h.key(KeyCode::Enter);
    assert_eq!(h.app.modal(), None);
    let effects = h.app.take_effects();
    let [Effect::Export { path, text }] = effects.as_slice() else {
        panic!("{effects:?}");
    };
    assert_eq!(
        *path,
        h.home
            .path()
            .join("Downloads/2026-11-02 demo cla 11111111.md")
    );
    assert!(
        text.starts_with("# /tmp/demo · cla · 2026-11-02 14:03\n"),
        "{text}"
    );
    assert!(text.contains("## you · 14:03\n\nWhy does the API client"));
    assert_eq!(
        toast(&h).0,
        "wrote ~/Downloads/2026-11-02 demo cla 11111111.md · 10 messages · redacted"
    );
}

#[test]
fn an_export_never_overwrites_a_file() {
    let mut h = rate_limit();
    let downloads = h.home.path().join("Downloads");
    std::fs::create_dir_all(&downloads).unwrap();
    std::fs::write(downloads.join("2026-11-02 demo cla 11111111.md"), "mine").unwrap();
    std::fs::write(
        downloads.join("2026-11-02 demo cla 11111111 (2).md"),
        "mine",
    )
    .unwrap();
    h.key(KeyCode::Char('x'));
    h.key(KeyCode::Enter);
    let effects = h.app.take_effects();
    let [Effect::Export { path, .. }] = effects.as_slice() else {
        panic!("{effects:?}");
    };
    assert_eq!(*path, downloads.join("2026-11-02 demo cla 11111111 (3).md"));
    assert_eq!(
        toast(&h).0,
        "wrote ~/Downloads/2026-11-02 demo cla 11111111 (3).md · 10 messages · redacted"
    );
}

#[test]
fn an_unredacted_export_rereads_the_store() {
    let mut h = Harness::with_secrets(&[]);
    h.search("planted token");
    h.key(KeyCode::Char('x'));
    h.key(KeyCode::Enter);
    let effects = h.app.take_effects();
    let [Effect::Export { text, .. }] = effects.as_slice() else {
        panic!("{effects:?}");
    };
    assert!(!text.contains(PLANTED));
    assert!(text.contains("ghp_…████████"));

    h.key(KeyCode::Char('x'));
    h.key(KeyCode::Down);
    h.key(KeyCode::Down);
    h.key(KeyCode::Char(' '));
    h.key(KeyCode::Enter);
    let effects = h.app.take_effects();
    let [Effect::Export { text, .. }] = effects.as_slice() else {
        panic!("{effects:?}");
    };
    assert!(text.contains(PLANTED));
    assert!(!toast(&h).0.contains("redacted"));
}

#[test]
fn reveal_asks_first_then_shows_the_secret_until_the_user_leaves_the_session() {
    let mut h = Harness::with_secrets(&[]);
    h.search("planted token");
    h.key(KeyCode::Char('v'));
    assert!(!h.screen().contains(PLANTED));
    h.key(KeyCode::Char('R'));
    assert_eq!(h.app.modal(), Some(Modal::Reveal));
    let screen = h.screen();
    assert!(
        screen.contains("this session holds 3 redacted values"),
        "{screen}"
    );
    insta::assert_snapshot!("reveal_modal", screen);

    h.key(KeyCode::Enter);
    assert_eq!(
        toast(&h),
        ("secret visible · R hides it again".into(), ToastKind::Warn)
    );
    let screen = h.screen();
    assert!(screen.contains(PLANTED), "{screen}");
    assert!(screen.contains("redaction off"));
    assert!(screen.contains("R hide secret"));
    // A copy now copies what is shown.
    h.key(KeyCode::Char('p'));
    assert!(copies(&mut h)[0].contains(PLANTED));

    // R hides it again.
    h.key(KeyCode::Char('R'));
    assert_eq!(toast(&h).0, "redaction back on");
    let screen = h.screen();
    assert!(!screen.contains(PLANTED));
    assert!(screen.contains("redaction on"));

    // Leaving the session (back to Results) brings redaction back.
    h.key(KeyCode::Char('R'));
    h.key(KeyCode::Enter);
    assert!(h.app.revealed());
    h.key(KeyCode::Esc);
    assert_eq!(h.app.screen(), Screen::Results);
    assert!(!h.app.revealed());
    h.key(KeyCode::Char('v'));
    assert!(!h.screen().contains(PLANTED));
}

#[test]
fn the_status_bar_shows_the_revealed_state_in_warn() {
    let mut h = Harness::with_secrets(&[]);
    h.search("planted token");
    h.key(KeyCode::Char('R'));
    h.key(KeyCode::Enter);
    let (x, y) = h.find("redaction off").expect("revealed");
    let buf = h.draw();
    let cell = &buf[(x, y)];
    assert_eq!(
        cell.fg,
        aigrep::theme::Palette::new(h.app.config().ui.theme, h.app.config().ui.accent, true,).warn
    );
}

#[test]
fn reveal_when_the_store_is_gone_says_so() {
    let mut h = Harness::with_secrets(&[]);
    h.search("planted token");
    let source: PathBuf = h
        .home
        .path()
        .join(".claude/projects/-tmp-vault/55555555-5555-4555-8555-555555555555.jsonl");
    std::fs::remove_file(source).unwrap();
    h.key(KeyCode::Char('R'));
    h.key(KeyCode::Enter);
    assert_eq!(
        toast(&h),
        ("source gone · can't reveal".into(), ToastKind::Warn)
    );
    assert!(!h.app.revealed());
}

#[test]
fn reveal_on_a_session_with_nothing_redacted_says_so() {
    let mut h = rate_limit();
    h.key(KeyCode::Char('R'));
    assert_eq!(h.app.modal(), None);
    assert_eq!(
        toast(&h),
        ("nothing redacted in this session".into(), ToastKind::Info)
    );
}

#[test]
fn reveal_and_copy_work_in_split_and_its_live_transcript() {
    let mut h = Harness::with_secrets(&[]);
    h.search("planted token");
    h.key(KeyCode::Char('2'));
    assert_eq!(h.app.screen(), Screen::Split);
    assert!(!h.screen().contains(PLANTED));
    h.key(KeyCode::Char('R'));
    assert_eq!(h.app.modal(), Some(Modal::Reveal));
    h.key(KeyCode::Enter);
    let screen = h.screen();
    assert!(screen.contains("ghp_eJGSSuZo"), "{screen}");
    assert!(screen.contains("redaction off"));
    h.key(KeyCode::Char('R'));
    let screen = h.screen();
    assert!(!screen.contains("ghp_eJGSSuZo"), "{screen}");
    h.key(KeyCode::Char('y'));
    assert_eq!(copies(&mut h), vec!["/tmp/vault".to_string()]);
}

/// Whether the screen cell at `(x, y)` is drawn in the palette's `bad`, bold.
fn bad_bold(h: &mut Harness, x: u16, y: u16) -> bool {
    let p = h.app.palette();
    let cell = h.draw()[(x, y)].clone();
    cell.fg == p.bad && cell.modifier.contains(ratatui::style::Modifier::BOLD)
}

#[test]
fn a_revealed_secret_is_drawn_bad_and_bold_in_the_reader_and_split() {
    let mut h = Harness::with_secrets(&[]);
    h.search("planted token");
    h.key(KeyCode::Char('v'));
    h.key(KeyCode::Char('R'));
    h.key(KeyCode::Enter);
    let (x, y) = h.find("ghp_eJGSSuZo").expect("revealed");
    assert!(bad_bold(&mut h, x, y) && bad_bold(&mut h, x + 6, y));
    // The text around it is not.
    assert!(!bad_bold(&mut h, x - 2, y));

    h.key(KeyCode::Esc);
    h.key(KeyCode::Char('2'));
    h.key(KeyCode::Char('R'));
    h.key(KeyCode::Enter);
    let (x, y) = h.find("ghp_eJGSSuZo").expect("revealed in split");
    assert!(bad_bold(&mut h, x + 4, y));
}
