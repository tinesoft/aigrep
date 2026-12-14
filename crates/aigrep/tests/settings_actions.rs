//! Seam 2: the Settings screen's Actions rows (editor, new pane, shell hook), and what `e` and
//! `w` return once they are changed.

mod common;

use std::fs;

use aigrep::app::{Effect, Modal, Screen, ToastKind};
use aigrep::config::Config;
use common::{config_text, selected_row, stable_screen, Harness};
use ratatui::crossterm::event::KeyCode;

fn argv(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

fn toast(h: &Harness) -> (String, ToastKind) {
    let t = h.app.toast().expect("a toast");
    (t.text.clone(), t.kind)
}

/// Opens Settings and moves down to the row labelled `label`.
fn select(h: &mut Harness, label: &str) {
    if h.app.screen() != Screen::Settings {
        h.key(KeyCode::Char('s'));
    }
    for _ in 0..40 {
        if selected_row(h).contains(&format!("▸ {label} ")) {
            return;
        }
        h.key(KeyCode::Down);
    }
    panic!("no `{label}` row:\n{}", h.screen());
}

/// Steps the row labelled `label` until it shows `value`.
fn set(h: &mut Harness, label: &str, value: &str) {
    select(h, label);
    for _ in 0..10 {
        if selected_row(h).contains(&format!("◂ {value} ▸")) {
            return;
        }
        h.key(KeyCode::Right);
    }
    panic!("`{label}` never shows `{value}`:\n{}", selected_row(h));
}

// ---------- editor ----------

#[test]
fn the_editor_row_cycles_and_writes_the_top_level_editor_key() {
    let mut h = Harness::new();
    select(&mut h, "editor (e)");
    assert!(selected_row(&mut h).contains("◂ $EDITOR ▸"));
    let screen = h.screen();
    assert!(screen.contains("# editor = $VISUAL / $EDITOR"), "{screen}");
    h.key(KeyCode::Right);
    assert!(selected_row(&mut h).contains("◂ code ▸"));
    assert!(
        config_text(&h).starts_with("editor = \"code\"\n"),
        "{}",
        config_text(&h)
    );
    assert!(h.screen().contains("editor = \"code\""));
    for next in ["zed", "nvim", "cursor", "$EDITOR"] {
        h.key(KeyCode::Right);
        assert!(
            selected_row(&mut h).contains(&format!("◂ {next} ▸")),
            "{next}"
        );
    }
    assert!(!config_text(&h).contains("editor"), "{}", config_text(&h));
    h.key(KeyCode::Left);
    assert!(selected_row(&mut h).contains("◂ cursor ▸"));
}

#[test]
fn a_custom_editor_from_the_file_is_shown_and_kept_in_the_cycle() {
    let mut h = Harness::with_config(Config {
        editor: Some("hx --vsplit".into()),
        ..Config::default()
    });
    select(&mut h, "editor (e)");
    assert!(selected_row(&mut h).contains("◂ hx --vsplit ▸"));
    // The custom value is last: the next one wraps round to `$EDITOR`.
    h.key(KeyCode::Right);
    assert!(selected_row(&mut h).contains("◂ $EDITOR ▸"));
    assert!(!config_text(&h).contains("editor"));
    h.key(KeyCode::Left);
    assert!(selected_row(&mut h).contains("◂ hx --vsplit ▸"));
    assert!(config_text(&h).contains("editor = \"hx --vsplit\""));
    // Saving another setting keeps it.
    set(&mut h, "new pane (w)", "off");
    assert!(config_text(&h).contains("editor = \"hx --vsplit\""));
}

#[test]
fn e_opens_the_project_with_the_editor_chosen_in_settings() {
    let mut h = Harness::with_vars(&[("EDITOR", "vim")]);
    h.search("rate limit");
    set(&mut h, "editor (e)", "zed");
    h.key(KeyCode::Esc);
    h.app.take_effects();
    h.key(KeyCode::Char('e'));
    assert_eq!(
        h.app.take_effects(),
        vec![Effect::OpenEditor {
            argv: argv(&["zed", "/tmp/demo"]),
            gui: true,
        }]
    );
    set(&mut h, "editor (e)", "$EDITOR");
    h.key(KeyCode::Esc);
    h.key(KeyCode::Char('e'));
    assert_eq!(
        h.app.take_effects(),
        vec![Effect::OpenEditor {
            argv: argv(&["vim", "/tmp/demo"]),
            gui: false,
        }]
    );
}

// ---------- new pane ----------

#[test]
fn the_pane_row_cycles_and_writes_actions_pane() {
    let mut h = Harness::new();
    select(&mut h, "new pane (w)");
    assert!(selected_row(&mut h).contains("◂ auto ▸"));
    for next in [
        "tmux",
        "zellij",
        "wezterm",
        "windows terminal",
        "off",
        "auto",
    ] {
        h.key(KeyCode::Right);
        assert!(
            selected_row(&mut h).contains(&format!("◂ {next} ▸")),
            "{next}"
        );
        if next == "windows terminal" {
            assert!(config_text(&h).contains("[actions]\npane = \"windows-terminal\""));
        }
    }
    assert!(!config_text(&h).contains("pane"), "{}", config_text(&h));
}

#[test]
fn pane_off_turns_w_off_with_the_no_pane_toast() {
    let mut h = Harness::with_vars(&[("TMUX", "/tmp/tmux-1000/default,1,0")]);
    h.search("rate limit");
    set(&mut h, "new pane (w)", "off");
    h.key(KeyCode::Esc);
    h.app.take_effects();
    h.key(KeyCode::Char('w'));
    assert_eq!(h.app.take_effects(), vec![]);
    assert_eq!(
        toast(&h),
        (
            "no pane · needs tmux, zellij, Windows Terminal or WezTerm".into(),
            ToastKind::Warn
        )
    );
    // "resume in a new pane" is off too.
    h.key(KeyCode::Char('r'));
    assert_eq!(h.app.modal(), Some(Modal::Resume));
    h.key(KeyCode::Char('w'));
    assert_eq!(h.app.modal(), Some(Modal::Resume));
    assert_eq!(h.app.take_effects(), vec![]);
}

#[test]
fn a_named_multiplexer_is_the_only_one_w_asks_for() {
    // tmux comes first in auto's order; zellij is picked.
    let mut h = Harness::with_vars(&[("TMUX", "x"), ("ZELLIJ", "0")]);
    h.search("rate limit");
    h.key(KeyCode::Char('w'));
    assert_eq!(
        h.app.take_effects(),
        vec![Effect::OpenPane(argv(&[
            "tmux",
            "split-window",
            "-h",
            "-c",
            "/tmp/demo"
        ]))]
    );
    set(&mut h, "new pane (w)", "zellij");
    h.key(KeyCode::Esc);
    h.app.take_effects();
    h.key(KeyCode::Char('w'));
    assert_eq!(
        h.app.take_effects(),
        vec![Effect::OpenPane(argv(&[
            "zellij",
            "action",
            "new-pane",
            "--cwd",
            "/tmp/demo"
        ]))]
    );
}

#[test]
fn a_named_multiplexer_that_isnt_running_is_unavailable() {
    let mut h = Harness::with_vars(&[("TMUX", "x")]);
    h.search("rate limit");
    set(&mut h, "new pane (w)", "wezterm");
    h.key(KeyCode::Esc);
    h.app.take_effects();
    h.key(KeyCode::Char('w'));
    assert_eq!(h.app.take_effects(), vec![]);
    assert_eq!(
        toast(&h),
        ("no pane · WezTerm is unavailable".into(), ToastKind::Warn)
    );
}

// ---------- shell hook ----------

#[test]
fn without_a_hook_the_row_says_not_installed_and_opens_the_init_modal() {
    let mut h = Harness::with_vars(&[("SHELL", "/bin/zsh")]);
    select(&mut h, "shell hook");
    assert!(selected_row(&mut h).contains("◂ not installed ▸"));
    let before = config_text(&h);
    h.key(KeyCode::Enter);
    assert_eq!(h.app.modal(), Some(Modal::Hook));
    assert_eq!(config_text(&h), before, "the hook row isn't saved");
    // Appending it from here copies no path.
    h.key(KeyCode::Enter);
    assert_eq!(h.app.modal(), None);
    let effects = h.app.take_effects();
    assert!(
        matches!(effects.as_slice(), [Effect::AppendHook { .. }]),
        "{effects:?}"
    );
    assert!(selected_row(&mut h).contains("◂ in rc · restart shell ▸"));
}

#[test]
fn a_hook_in_the_rc_file_asks_for_a_restart() {
    let mut h = Harness::with_home_vars(
        &|home| {
            fs::write(
                home.join(".zshrc"),
                aigrep_core::hook::Shell::Zsh.rc_block(true),
            )
            .unwrap()
        },
        &[("SHELL", "/bin/zsh")],
    );
    select(&mut h, "shell hook");
    assert!(selected_row(&mut h).contains("◂ in rc · restart shell ▸"));
    h.key(KeyCode::Right);
    assert_eq!(h.app.modal(), Some(Modal::Hook));
}

#[test]
fn an_active_hook_shows_a_toast_instead() {
    let mut h = Harness::with_vars(&[("AIGREP_CD_FILE", "/tmp/aigrep-cd")]);
    select(&mut h, "shell hook");
    assert!(selected_row(&mut h).contains("◂ active ▸"));
    h.key(KeyCode::Right);
    assert_eq!(h.app.modal(), None);
    assert_eq!(toast(&h), ("shell hook is active".into(), ToastKind::Info));
    let screen = stable_screen(&mut h);
    assert!(screen.contains("Lets enter cd into a project"), "{screen}");
}
