//! Seam 2: `enter` on a hit and the shell hook. The App returns effects as values; these tests
//! assert them (the executor that performs them is smoke-tested in `tui::effects`).

mod common;

use std::path::PathBuf;

use aigrep::app::{Control, Effect, Modal, ToastKind};
use common::Harness;
use ratatui::crossterm::event::KeyCode;

/// A Harness whose `$SHELL` is zsh, with `aigrep` on `PATH` and the hook active (when `cd_file`).
fn harness(cd_file: Option<&str>, path_has_aigrep: bool) -> (Harness, tempfile::TempDir) {
    let bin = tempfile::TempDir::new().unwrap();
    if path_has_aigrep {
        std::fs::write(bin.path().join("aigrep"), "").unwrap();
    }
    let path = bin.path().display().to_string();
    let mut vars = vec![("SHELL", "/bin/zsh"), ("PATH", path.as_str())];
    if let Some(f) = cd_file {
        vars.push(("AIGREP_CD_FILE", f));
    }
    (Harness::with_vars(&vars), bin)
}

fn toast(h: &Harness) -> (String, ToastKind) {
    let t = h.app.toast().expect("a toast");
    (t.text.clone(), t.kind)
}

#[test]
fn enter_with_the_hook_active_leaves_a_pending_cd_for_exit() {
    let (mut h, _bin) = harness(Some("/tmp/aigrep-cd.abc"), true);
    h.search("rate limit");
    h.key(KeyCode::Enter);
    assert_eq!(
        toast(&h),
        (
            "on exit your shell will cd /tmp/demo · q to quit now".into(),
            ToastKind::Good
        )
    );
    assert_eq!(h.app.take_effects(), vec![]);
    assert_eq!(
        h.app.exit_effects(),
        vec![Effect::Cd {
            file: PathBuf::from("/tmp/aigrep-cd.abc"),
            dir: PathBuf::from("/tmp/demo"),
        }]
    );
    assert_eq!(
        h.app.summary(),
        "aigrep · 5 hits in 3 sessions · read-only, nothing changed · cd /tmp/demo"
    );
    h.key(KeyCode::Char('q'));
    let screen = h.screen();
    assert!(screen.contains("Nothing was changed — aigrep is read-only."));
    assert!(screen.contains("on exit cd /tmp/demo"));
    insta::assert_snapshot!(screen);
    assert_eq!(h.key(KeyCode::Char('q')), Control::Quit);
}

#[test]
fn no_cd_is_written_when_nothing_was_picked() {
    let (mut h, _bin) = harness(Some("/tmp/aigrep-cd.abc"), true);
    h.search("rate limit");
    assert_eq!(h.app.exit_effects(), vec![]);
    assert_eq!(
        h.app.summary(),
        "aigrep · 5 hits in 3 sessions · read-only, nothing changed"
    );
}

#[test]
fn without_the_hook_in_the_rc_enter_offers_it() {
    let (mut h, _bin) = harness(None, true);
    h.search("rate limit");
    h.key(KeyCode::Enter);
    assert_eq!(h.app.modal(), Some(Modal::Hook));
    let screen = h.screen();
    assert!(screen.contains("# ~/.zshrc"));
    assert!(screen.contains("eval \"$(aigrep init zsh)\""));
    assert!(screen.contains("[enter] append to ~/.zshrc"));
    insta::assert_snapshot!(screen);
}

#[test]
fn tab_switches_the_shell_and_c_copies_its_line() {
    let (mut h, _bin) = harness(None, true);
    h.search("rate limit");
    h.key(KeyCode::Enter);
    h.key(KeyCode::Tab);
    h.key(KeyCode::Tab);
    let screen = h.screen();
    assert!(screen.contains("# ~/.config/fish/config.fish"));
    assert!(screen.contains("aigrep init fish | source"));
    h.key(KeyCode::Char('c'));
    assert_eq!(
        h.app.take_effects(),
        vec![Effect::Copy("aigrep init fish | source".into())]
    );
    assert_eq!(toast(&h).0, "copied the hook line");
    h.click_text(" pwsh ");
    assert!(h
        .screen()
        .contains("Invoke-Expression (& aigrep init pwsh | Out-String)"));
}

#[test]
fn enter_in_the_hook_modal_appends_to_the_rc_and_copies_the_path() {
    let (mut h, _bin) = harness(None, true);
    h.search("rate limit");
    h.key(KeyCode::Enter);
    h.key(KeyCode::Enter);
    assert_eq!(h.app.modal(), None);
    assert_eq!(
        h.app.take_effects(),
        vec![
            Effect::AppendHook {
                rc: h.home.path().join(".zshrc"),
                text: "# >>> aigrep >>>\neval \"$(aigrep init zsh)\"\n# <<< aigrep <<<\n".into(),
            },
            Effect::Copy("/tmp/demo".into()),
        ]
    );
    assert_eq!(
        toast(&h),
        (
            "added to ~/.zshrc · path copied · start aigrep with \"aigrep\" in a new shell".into(),
            ToastKind::Good
        )
    );
    assert_eq!(h.app.exit_effects(), vec![]);
    assert_eq!(
        h.app.summary(),
        "aigrep · 5 hits in 3 sessions · added hook to ~/.zshrc"
    );
    h.key(KeyCode::Char('q'));
    let screen = h.screen();
    assert!(screen.contains("aigrep only added the shell hook to ~/.zshrc."));
    insta::assert_snapshot!(screen);
    // The hook is in the rc now, but this aigrep still runs outside it.
    h.key(KeyCode::Esc);
    h.key(KeyCode::Enter);
    assert_eq!(h.app.modal(), None);
    assert_eq!(
        toast(&h).0,
        "this aigrep didn't start through the hook · path copied · run \"aigrep\""
    );
}

#[test]
fn a_failed_append_says_so_and_changes_nothing() {
    let (mut h, _bin) = harness(None, true);
    h.search("rate limit");
    h.key(KeyCode::Enter);
    h.key(KeyCode::Enter);
    let effects = h.app.take_effects();
    h.app.effect_failed(&effects[0], "permission denied");
    assert_eq!(
        toast(&h),
        (
            "couldn't write ~/.zshrc · permission denied".into(),
            ToastKind::Warn
        )
    );
    assert_eq!(
        h.app.summary(),
        "aigrep · 5 hits in 3 sessions · read-only, nothing changed"
    );
}

#[test]
fn without_aigrep_on_path_the_rc_gets_the_static_wrapper() {
    let (mut h, _bin) = harness(None, false);
    h.search("rate limit");
    h.key(KeyCode::Enter);
    let screen = h.screen();
    assert!(screen.contains("# >>> aigrep >>> · aigrep() wrapper"));
    insta::assert_snapshot!(screen);
    h.key(KeyCode::Enter);
    let effects = h.app.take_effects();
    let Effect::AppendHook { text, .. } = &effects[0] else {
        panic!("{effects:?}")
    };
    assert!(text.starts_with("# >>> aigrep >>>\naigrep() {"));
    assert!(text.contains("npx -y @aigrep/cli"));
}

#[test]
fn a_hook_already_in_the_rc_copies_the_path_and_says_why() {
    let (mut h, _bin) = harness(None, true);
    std::fs::write(
        h.home.path().join(".zshrc"),
        "export X=1\neval \"$(aigrep init zsh)\"\n",
    )
    .unwrap();
    h.search("rate limit");
    h.key(KeyCode::Enter);
    assert_eq!(h.app.modal(), None);
    assert_eq!(h.app.take_effects(), vec![Effect::Copy("/tmp/demo".into())]);
    assert_eq!(
        toast(&h),
        (
            "this aigrep didn't start through the hook · path copied · run \"aigrep\"".into(),
            ToastKind::Warn
        )
    );
}

#[test]
fn an_unsupported_shell_gets_the_copy_fallback() {
    let mut h = Harness::with_vars(&[("SHELL", "/usr/bin/nu")]);
    h.search("rate limit");
    h.key(KeyCode::Enter);
    assert_eq!(h.app.modal(), None);
    assert_eq!(h.app.take_effects(), vec![Effect::Copy("/tmp/demo".into())]);
    assert_eq!(
        toast(&h),
        (
            "nu has no aigrep hook · path copied · supported: zsh bash fish pwsh".into(),
            ToastKind::Warn
        )
    );
}

#[test]
fn enter_on_an_orphaned_session_does_not_cd() {
    let (mut h, _bin) = harness(Some("/tmp/aigrep-cd.abc"), true);
    h.search("rate limit");
    h.click_text("/tmp/gone");
    h.key(KeyCode::Enter);
    assert_eq!(h.app.modal(), Some(Modal::Orphan));
    assert_eq!(h.app.exit_effects(), vec![]);
}
