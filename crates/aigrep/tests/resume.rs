//! Seam 2: `r` resume, `o` pane, `e` editor and orphans. The App returns effects as values;
//! these tests assert them (the executor is smoke-tested in `effects`).

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use aigrep::app::{Control, Effect, Modal, Screen, ToastKind};
use common::Harness;
use ratatui::crossterm::event::KeyCode;
use tempfile::TempDir;

const CLA: &str = "11111111-1111-4111-8111-111111111111";
const CPC: &str = "c0ffee00-0000-4000-8000-000000000001";
const NOP: &str = "c0ffee00-0000-4000-8000-000000000002";

/// A folder holding empty files named `bins`, for `PATH`.
fn bin_dir(bins: &[&str]) -> TempDir {
    let dir = TempDir::new().unwrap();
    for b in bins {
        fs::write(dir.path().join(b), "").unwrap();
    }
    dir
}

/// Copilot CLI sessions (it resumes from any folder): one in the deleted `/tmp/gone`, one with
/// no project recorded.
fn copilot_sessions(home: &Path) {
    for (id, cwd, text) in [
        (CPC, Some("/tmp/gone"), "orphan copilot question"),
        (NOP, None, "homeless copilot question"),
    ] {
        let dir = home.join(".copilot/session-state").join(id);
        fs::create_dir_all(&dir).unwrap();
        let context = cwd
            .map(|c| format!(r#","context":{{"cwd":"{c}","branch":"main"}}"#))
            .unwrap_or_default();
        let ws = cwd.map(|c| format!("cwd: {c}\n")).unwrap_or_default();
        fs::write(
            dir.join("workspace.yaml"),
            format!("id: {id}\n{ws}created_at: 2026-12-01T10:00:00.000Z\nupdated_at: 2026-12-01T10:03:00.000Z\n"),
        )
        .unwrap();
        let events = [
            format!(
                r#"{{"id":"e1","timestamp":"2026-12-01T10:00:00.000Z","parentId":null,"type":"session.start","data":{{"sessionId":"{id}","version":1,"producer":"copilot-agent","startTime":"2026-12-01T10:00:00.000Z"{context}}}}}"#
            ),
            format!(
                r#"{{"id":"e2","timestamp":"2026-12-01T10:01:00.000Z","parentId":null,"type":"user.message","data":{{"content":"{text}"}}}}"#
            ),
        ];
        fs::write(dir.join("events.jsonl"), events.join("\n") + "\n").unwrap();
    }
}

fn harness(vars: &[(&str, &str)]) -> Harness {
    Harness::with_home_vars(&copilot_sessions, vars)
}

fn toast(h: &Harness) -> (String, ToastKind) {
    let t = h.app.toast().expect("a toast");
    (t.text.clone(), t.kind)
}

fn argv(words: &[&str]) -> Vec<String> {
    words.iter().map(|w| w.to_string()).collect()
}

#[test]
fn r_shows_the_resume_modal_with_the_command_and_folder() {
    let bin = bin_dir(&["claude"]);
    let mut h = harness(&[("PATH", bin.path().to_str().unwrap())]);
    h.search("rate limit");
    h.key(KeyCode::Char('r'));
    assert_eq!(h.app.modal(), Some(Modal::Resume));
    let screen = h.screen();
    assert!(
        screen.contains(&format!("$ claude --resume {CLA}")),
        "{screen}"
    );
    assert!(screen.contains("o: needs tmux, zellij, Windows Terminal or WezTerm"));
    insta::assert_snapshot!(screen);
}

#[test]
fn enter_resumes_after_writing_the_project_to_the_cd_file() {
    let bin = bin_dir(&["claude"]);
    let mut h = harness(&[
        ("PATH", bin.path().to_str().unwrap()),
        ("AIGREP_CD_FILE", "/tmp/aigrep-cd.abc"),
    ]);
    h.search("rate limit");
    h.key(KeyCode::Char('r'));
    assert_eq!(h.key(KeyCode::Enter), Control::Quit);
    assert_eq!(h.app.take_effects(), vec![]);
    assert_eq!(
        h.app.exit_effects(),
        vec![
            Effect::Cd {
                file: PathBuf::from("/tmp/aigrep-cd.abc"),
                dir: PathBuf::from("/tmp/demo"),
            },
            Effect::Resume {
                dir: PathBuf::from("/tmp/demo"),
                argv: argv(&["claude", "--resume", CLA]),
            },
        ]
    );
    assert_eq!(
        h.app.summary(),
        "aigrep · resuming 11111111 in Claude Code · /tmp/demo"
    );
}

#[test]
fn without_the_hook_resume_writes_no_cd_file() {
    let bin = bin_dir(&["claude"]);
    let mut h = harness(&[("PATH", bin.path().to_str().unwrap())]);
    h.search("rate limit");
    h.key(KeyCode::Char('r'));
    h.key(KeyCode::Enter);
    assert_eq!(
        h.app.exit_effects(),
        vec![Effect::Resume {
            dir: PathBuf::from("/tmp/demo"),
            argv: argv(&["claude", "--resume", CLA]),
        }]
    );
}

#[test]
fn a_harness_missing_from_path_keeps_the_tui_and_c_copies_the_command() {
    let mut h = harness(&[("PATH", "/nonexistent")]);
    h.search("rate limit");
    h.key(KeyCode::Char('r'));
    assert_eq!(h.key(KeyCode::Enter), Control::Continue);
    assert_eq!(h.app.modal(), Some(Modal::Resume));
    assert_eq!(
        toast(&h),
        (
            "claude isn't on PATH · c copies the command".into(),
            ToastKind::Warn
        )
    );
    assert_eq!(h.app.exit_effects(), vec![]);
    h.key(KeyCode::Char('c'));
    assert_eq!(
        h.app.take_effects(),
        vec![Effect::Copy(format!("claude --resume {CLA}"))]
    );
    h.key(KeyCode::Esc);
    assert_eq!(h.app.modal(), None);
}

#[test]
fn a_session_that_cannot_resume_says_why() {
    let mut h = harness(&[]);
    h.search("rate limit");
    h.click_text("Find every place");
    h.resize(180, 40);
    let hints = h.row(37);
    assert!(
        hints.contains("r resume (subagent · resume the parent session)"),
        "{hints}"
    );
    h.key(KeyCode::Char('r'));
    assert_eq!(h.app.modal(), None);
    assert_eq!(
        toast(&h),
        (
            "Claude Code can't resume this session · subagent · resume the parent session".into(),
            ToastKind::Warn
        )
    );
}

#[test]
fn o_opens_a_pane_in_the_project_and_the_resume_modal_resumes_there() {
    let bin = bin_dir(&["claude"]);
    let mut h = harness(&[
        ("PATH", bin.path().to_str().unwrap()),
        ("TMUX", "/tmp/tmux-1000/default,1,0"),
        ("WEZTERM_PANE", "0"),
    ]);
    h.search("rate limit");
    assert_eq!(h.key(KeyCode::Char('o')), Control::Continue);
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
    assert_eq!(
        toast(&h),
        (
            "opened a new tmux pane in /tmp/demo".into(),
            ToastKind::Info
        )
    );
    h.key(KeyCode::Char('r'));
    assert!(!h.screen().contains("o: needs tmux"));
    assert_eq!(h.key(KeyCode::Char('o')), Control::Continue);
    assert_eq!(h.app.modal(), None);
    assert_eq!(
        h.app.take_effects(),
        vec![Effect::OpenPane(argv(&[
            "tmux",
            "split-window",
            "-h",
            "-c",
            "/tmp/demo",
            "claude",
            "--resume",
            CLA
        ]))]
    );
    assert_eq!(h.app.exit_effects(), vec![]);
}

#[test]
fn without_a_pane_o_is_off_with_the_reason() {
    let mut h = harness(&[]);
    h.search("rate limit");
    h.key(KeyCode::Char('o'));
    assert_eq!(h.app.take_effects(), vec![]);
    assert_eq!(
        toast(&h),
        (
            "no pane · needs tmux, zellij, Windows Terminal or WezTerm".into(),
            ToastKind::Warn
        )
    );
    h.key(KeyCode::Char('r'));
    let hints = h.row(37);
    assert!(
        hints.contains("o in a new pane (needs tmux, zellij, Windows Terminal or WezTerm)"),
        "{hints}"
    );
    h.key(KeyCode::Char('o'));
    assert_eq!(h.app.modal(), Some(Modal::Resume));
    assert_eq!(h.app.take_effects(), vec![]);
}

#[test]
fn e_opens_a_gui_editor_detached() {
    let mut h = harness(&[("VISUAL", "code --new-window"), ("EDITOR", "vim")]);
    h.search("rate limit");
    h.key(KeyCode::Char('e'));
    assert_eq!(
        h.app.take_effects(),
        vec![Effect::OpenEditor {
            argv: argv(&["code", "--new-window", "/tmp/demo"]),
            gui: true,
        }]
    );
    assert_eq!(
        toast(&h),
        ("opening /tmp/demo in code".into(), ToastKind::Info)
    );
}

#[test]
fn e_with_a_terminal_editor_suspends_the_tui() {
    let mut h = harness(&[("EDITOR", "vim")]);
    h.search("rate limit");
    h.key(KeyCode::Char('e'));
    assert_eq!(
        h.app.take_effects(),
        vec![Effect::OpenEditor {
            argv: argv(&["vim", "/tmp/demo"]),
            gui: false,
        }]
    );
}

#[test]
fn e_falls_back_to_the_platform_opener() {
    let mut h = harness(&[]);
    h.search("rate limit");
    h.key(KeyCode::Char('e'));
    assert_eq!(
        h.app.take_effects(),
        vec![Effect::OpenEditor {
            argv: argv(&["xdg-open", "/tmp/demo"]),
            gui: true,
        }]
    );
}

#[test]
fn projects_are_checked_once_at_startup() {
    let mut h = harness(&[]);
    let mut checked = h.checked.borrow().clone();
    checked.sort();
    assert!(checked.contains(&PathBuf::from("/tmp/demo")), "{checked:?}");
    assert!(checked.contains(&PathBuf::from("/tmp/gone")), "{checked:?}");
    let n = h.checked.borrow().len();
    h.search("rate limit");
    h.screen();
    h.key(KeyCode::Enter);
    assert_eq!(h.checked.borrow().len(), n, "no check after startup");
}

#[test]
fn an_orphan_opens_the_orphan_modal_for_every_folder_action() {
    let bin = bin_dir(&["claude"]);
    let mut h = harness(&[
        ("PATH", bin.path().to_str().unwrap()),
        ("TMUX", "x"),
        ("AIGREP_CD_FILE", "/tmp/aigrep-cd.abc"),
    ]);
    h.search("rate limit");
    h.click_text("/tmp/gone");
    for key in [
        KeyCode::Enter,
        KeyCode::Char('r'),
        KeyCode::Char('e'),
        KeyCode::Char('o'),
    ] {
        h.key(key);
        assert_eq!(h.app.modal(), Some(Modal::Orphan), "{key:?}");
        assert_eq!(h.app.take_effects(), vec![]);
        h.key(KeyCode::Esc);
    }
    h.key(KeyCode::Char('r'));
    let screen = h.screen();
    assert!(screen.contains("Claude Code resumes only from the project folder"));
    assert!(screen.contains("2 sessions in 2 harnesses · transcripts stay searchable"));
    insta::assert_snapshot!(screen);
    // `resume in ~` is off for a harness that resumes only from the project folder.
    assert_eq!(h.key(KeyCode::Char('r')), Control::Continue);
    assert_eq!(h.app.modal(), Some(Modal::Orphan));
    assert_eq!(h.app.exit_effects(), vec![]);
    h.key(KeyCode::Char('a'));
    assert_eq!(
        h.app.take_effects(),
        vec![Effect::Copy("npx aikill".into())]
    );
    assert_eq!(h.app.modal(), None);
    h.key(KeyCode::Char('e'));
    h.key(KeyCode::Char('y'));
    assert_eq!(h.app.take_effects(), vec![Effect::Copy("/tmp/gone".into())]);
    assert_eq!(
        toast(&h),
        ("copied /tmp/gone (folder deleted)".into(), ToastKind::Good)
    );
}

#[test]
fn an_orphan_resumes_in_home_when_its_harness_allows_it() {
    let bin = bin_dir(&["copilot"]);
    let mut h = harness(&[
        ("PATH", bin.path().to_str().unwrap()),
        ("AIGREP_CD_FILE", "/tmp/aigrep-cd.abc"),
    ]);
    h.search("orphan copilot");
    h.key(KeyCode::Char('r'));
    assert_eq!(h.app.modal(), Some(Modal::Orphan));
    assert!(!h.screen().contains("resumes only from the project folder"));
    assert_eq!(h.key(KeyCode::Char('r')), Control::Quit);
    let home = h.home.path().to_path_buf();
    assert_eq!(
        h.app.exit_effects(),
        vec![Effect::Resume {
            dir: home,
            argv: argv(&["copilot", "--resume", CPC]),
        }],
        "nothing written to the cd file for resume in ~"
    );
    assert_eq!(
        h.app.summary(),
        "aigrep · resuming c0ffee00 in Copilot CLI · ~"
    );
}

#[test]
fn a_session_with_no_project_has_cd_editor_and_pane_off_and_is_no_orphan() {
    let mut h = harness(&[("TMUX", "x"), ("EDITOR", "vim")]);
    h.search("homeless copilot");
    for key in [KeyCode::Enter, KeyCode::Char('e'), KeyCode::Char('o')] {
        h.key(key);
        assert_eq!(h.app.modal(), None, "{key:?}");
        assert_eq!(
            toast(&h),
            (
                "no project recorded · cd, editor and pane are off".into(),
                ToastKind::Warn
            )
        );
        assert_eq!(h.app.take_effects(), vec![]);
    }
    h.key(KeyCode::Char('r'));
    assert_eq!(h.app.modal(), Some(Modal::Resume));
}

#[test]
fn the_reader_has_the_same_actions() {
    let bin = bin_dir(&["claude"]);
    let mut h = harness(&[("PATH", bin.path().to_str().unwrap()), ("EDITOR", "vim")]);
    h.search("rate limit");
    h.key(KeyCode::Char('v'));
    assert_eq!(h.app.screen(), Screen::Reader);
    h.key(KeyCode::Char('e'));
    assert_eq!(
        h.app.take_effects(),
        vec![Effect::OpenEditor {
            argv: argv(&["vim", "/tmp/demo"]),
            gui: false,
        }]
    );
    h.key(KeyCode::Char('r'));
    assert_eq!(h.app.modal(), Some(Modal::Resume));
    assert_eq!(h.key(KeyCode::Enter), Control::Quit);
    assert_eq!(
        h.app.exit_effects(),
        vec![Effect::Resume {
            dir: PathBuf::from("/tmp/demo"),
            argv: argv(&["claude", "--resume", CLA]),
        }]
    );
}
