//! Seam 2: the launch modal, shown before the index is rebuilt when that drops removed sessions
//! (ADR 0007).

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use aigrep::app::{Answer, App, AppOptions, RebuildPrompt, Screen};
use aigrep::config::Config;
use aigrep_core::{
    Aigrep, AtStake, DroppedSessions, Env, Error, HarnessId, IndexEvent, IndexState, RescanSummary,
    Trigger,
};
use common::{lines, Harness, H, W};
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::Terminal;
use tempfile::TempDir;

/// The launch modal over an index of another format, built from the fixture homes, in which every
/// Codex session and one Claude Code session are removed ones.
struct Launch {
    home: TempDir,
    aigrep_home: TempDir,
    prompt: RebuildPrompt,
    term: Terminal<TestBackend>,
}

/// Gives the index at `db` another format.
fn change_format(db: &Path) -> rusqlite::Connection {
    let conn = rusqlite::Connection::open(db).unwrap();
    let version: i32 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap();
    conn.pragma_update(None, "user_version", version + 1)
        .unwrap();
    conn
}

impl Launch {
    fn new() -> Self {
        Self::with(|db| drop(change_format(db)))
    }

    fn damaged() -> Self {
        Self::with(|db| fs::write(db, "not an index at all").unwrap())
    }

    /// `refuse` makes the index at this path one that [`Aigrep::open`] refuses.
    fn with(refuse: impl Fn(&Path)) -> Self {
        let Harness {
            app,
            home,
            aigrep_home,
            ..
        } = Harness::new();
        drop(app);
        let env = env(&home, &aigrep_home);
        fs::remove_dir_all(home.path().join(".codex")).unwrap();
        fs::remove_dir_all(home.path().join(".claude/projects/-tmp-gone")).unwrap();
        Aigrep::open(env.clone())
            .unwrap()
            .rescan(&mut |_| {})
            .unwrap();
        refuse(&aigrep_home.path().join("index.db"));
        let Err(Error::WouldDropRemoved(at_stake)) = Aigrep::open(env.clone()) else {
            panic!("the index opens");
        };
        let prompt = RebuildPrompt::new(env, at_stake, &Config::default(), true);
        Launch {
            home,
            aigrep_home,
            prompt,
            term: Terminal::new(TestBackend::new(W, H)).unwrap(),
        }
    }

    fn env(&self) -> Env {
        env(&self.home, &self.aigrep_home)
    }

    /// Asks again, as the next launch does.
    fn relaunch(&mut self) {
        let Err(Error::WouldDropRemoved(at_stake)) = Aigrep::open(self.env()) else {
            panic!("the index opens");
        };
        self.prompt = RebuildPrompt::new(self.env(), at_stake, &Config::default(), true);
    }

    fn at_stake(&self) -> DroppedSessions {
        match Aigrep::open(self.env()) {
            Err(Error::WouldDropRemoved(AtStake::Sessions(dropped))) => *dropped,
            Err(e) => panic!("{e}"),
            Ok(_) => panic!("the index opens"),
        }
    }

    /// What the prompt answers once the export `answer` may have started is over.
    fn exported(&mut self, mut answer: Answer) -> Answer {
        while answer == Answer::Wait && self.prompt.exporting() {
            std::thread::sleep(std::time::Duration::from_millis(5));
            answer = self.prompt.tick();
        }
        answer
    }

    /// The rebuilt index, with everything at stake agreed to.
    fn rebuilt(&mut self) -> Aigrep {
        self.prompt.open().unwrap().expect("asked again")
    }

    fn screen(&mut self) -> String {
        let prompt = &mut self.prompt;
        self.term.draw(|f| prompt.draw(f)).unwrap();
        lines(self.term.backend().buffer()).join("\n")
    }

    fn press(&mut self, code: KeyCode, modifiers: KeyModifiers) -> Answer {
        self.screen();
        self.prompt.key(KeyEvent::new(code, modifiers))
    }

    fn key(&mut self, code: KeyCode) -> Answer {
        self.press(code, KeyModifiers::NONE)
    }

    fn ctrl(&mut self, c: char) -> Answer {
        self.press(KeyCode::Char(c), KeyModifiers::CONTROL)
    }

    /// Left click on the first cell of `text`.
    fn click(&mut self, text: &str) -> Answer {
        let screen = self.screen();
        let (y, line) = screen
            .lines()
            .enumerate()
            .find(|(_, l)| l.contains(text))
            .unwrap_or_else(|| panic!("`{text}` is not on screen:\n{screen}"));
        let x = line[..line.find(text).unwrap()].chars().count();
        self.click_at(x as u16, y as u16)
    }

    fn click_at(&mut self, column: u16, row: u16) -> Answer {
        self.prompt.mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column,
            row,
            modifiers: KeyModifiers::NONE,
        })
    }

    /// Opens the export prompt and replaces its folder.
    fn export_to(&mut self, folder: &str) -> Answer {
        self.key(KeyCode::Enter);
        self.ctrl('u');
        for c in folder.chars() {
            assert_eq!(self.key(KeyCode::Char(c)), Answer::Wait);
        }
        let answer = self.key(KeyCode::Enter);
        self.exported(answer)
    }

    /// Every file under `AIGREP_HOME`, with its bytes.
    fn index_files(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut files = BTreeMap::new();
        let mut dirs = vec![self.aigrep_home.path().to_path_buf()];
        while let Some(dir) = dirs.pop() {
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    files.insert(path.clone(), vec![]);
                    dirs.push(path);
                } else {
                    files.insert(path.clone(), fs::read(path).unwrap());
                }
            }
        }
        files
    }
}

fn env(home: &TempDir, aigrep_home: &TempDir) -> Env {
    let vars = [(
        "AIGREP_HOME".to_string(),
        aigrep_home.path().display().to_string(),
    )];
    Env::new(
        home.path().to_path_buf(),
        home.path().join(".local/share"),
        vars,
    )
}

fn files_in(dir: &Path) -> usize {
    fs::read_dir(dir).unwrap().count()
}

#[test]
fn the_modal_says_what_a_rebuild_drops() {
    let mut l = Launch::new();
    insta::assert_snapshot!(l.screen());
}

#[test]
fn the_export_prompt_suggests_a_folder() {
    let mut l = Launch::new();
    assert_eq!(l.key(KeyCode::Enter), Answer::Wait);
    insta::assert_snapshot!(l.screen());
}

#[test]
fn quitting_leaves_the_index_byte_identical() {
    let quits: [&dyn Fn(&mut Launch) -> Answer; 5] = [
        &|l| l.key(KeyCode::Char('q')),
        &|l| l.key(KeyCode::Esc),
        &|l| l.ctrl('c'),
        &|l| l.click("[q] quit"),
        &|l| {
            l.key(KeyCode::Enter);
            l.ctrl('c')
        },
    ];
    let mut l = Launch::new();
    let before = l.index_files();
    for (i, quit) in quits.iter().enumerate() {
        assert_eq!(quit(&mut l), Answer::Quit, "{i}");
        assert!(l.index_files() == before, "{i}");
    }
}

#[test]
fn nothing_but_an_answer_leaves_the_modal() {
    let mut l = Launch::new();
    let before = l.index_files();
    let modal = l.screen();
    // `ctrl-r` reindexes elsewhere; `R` and a click outside aren't answers either.
    assert_eq!(l.ctrl('r'), Answer::Wait);
    assert_eq!(l.key(KeyCode::Char('R')), Answer::Wait);
    assert_eq!(l.click_at(0, 0), Answer::Wait);
    l.prompt.tick();
    assert_eq!(l.screen(), modal);
    assert!(l.index_files() == before);
}

#[test]
fn r_rebuilds_without_exporting() {
    let mut l = Launch::new();
    let dropped: usize = l.at_stake().count();
    let Answer::Rebuild(done) = l.key(KeyCode::Char('r')) else {
        panic!("no rebuild");
    };
    assert_eq!(
        done,
        format!("index rebuilt · dropped {dropped} removed sessions")
    );
    assert!(!l.home.path().join("Downloads").exists());
}

#[test]
fn export_writes_every_removed_session_then_rebuilds() {
    let mut l = Launch::new();
    let before = l.index_files();
    let removed: usize = l.at_stake().count();
    l.key(KeyCode::Enter);
    let answer = l.click("[enter] export and rebuild");
    let Answer::Rebuild(done) = l.exported(answer) else {
        panic!("no rebuild:\n{}", l.screen());
    };
    assert_eq!(
        done,
        format!(
            "index rebuilt · {removed} removed sessions exported to ~/Downloads/aigrep-removed"
        )
    );
    assert_eq!(
        files_in(&l.home.path().join("Downloads/aigrep-removed")),
        removed
    );
    assert!(
        l.index_files() == before,
        "the prompt itself rebuilds nothing"
    );
}

#[test]
fn sessions_that_vanished_since_the_last_rescan_are_counted_and_exported() {
    let mut l = Launch::new();
    let before = l.at_stake();
    fs::remove_dir_all(l.home.path().join(".claude/projects")).unwrap();
    l.relaunch();

    let now = l.at_stake();
    let total = now.count();
    let vanished = total - before.count();
    assert!(vanished > 0);
    assert_eq!(now.others, before.others - vanished);
    let screen = l.screen();
    for part in [
        format!("rebuilding drops {total} removed sessions"),
        format!("rebuilt    {} sessions, read again", now.others),
    ] {
        assert!(screen.contains(&part), "no {part:?} in:\n{screen}");
    }

    assert!(matches!(l.export_to("~/kept"), Answer::Rebuild(_)));
    assert_eq!(files_in(&l.home.path().join("kept")), total);
}

#[test]
fn the_folder_is_typed_and_its_tilde_expands() {
    let mut l = Launch::new();
    let Answer::Rebuild(done) = l.export_to("~/my old sessions/x") else {
        panic!("no rebuild:\n{}", l.screen());
    };
    assert!(done.ends_with(" exported to ~/my old sessions/x"), "{done}");
    assert!(files_in(&l.home.path().join("my old sessions/x")) > 0);
}

#[test]
fn an_empty_folder_exports_nothing() {
    let mut l = Launch::new();
    assert_eq!(l.export_to("  "), Answer::Wait);
    assert_eq!(l.click("export and rebuild"), Answer::Wait);
    // Clicking `clear` clears it, and doesn't type.
    l.key(KeyCode::Char('x'));
    l.click("[ctrl-u] clear");
    assert_eq!(l.key(KeyCode::Enter), Answer::Wait);
    assert!(l.screen().contains("created if it doesn't exist"));
}

#[test]
fn a_failed_export_stays_in_the_prompt_and_drops_nothing() {
    let mut l = Launch::new();
    fs::write(l.home.path().join("file"), "mine").unwrap();
    let before = l.index_files();

    assert_eq!(l.export_to("~/file"), Answer::Wait);

    assert!(l.index_files() == before);
    insta::assert_snapshot!(l.screen());
    // Typing again clears the error, and another folder works.
    l.key(KeyCode::Char('s'));
    assert!(!l.screen().contains('✗'));
    let answer = l.key(KeyCode::Enter);
    assert!(matches!(l.exported(answer), Answer::Rebuild(_)));
}

#[test]
fn an_export_that_fails_for_another_reason_says_so() {
    // A removed session of a harness only a later aigrep knows.
    let mut l = Launch::with(|db| {
        change_format(db)
            .execute(
                "UPDATE sessions SET harness = 'new' WHERE harness = 'cdx'",
                [],
            )
            .unwrap();
    });
    let before = l.index_files();
    l.key(KeyCode::Enter);
    let answer = l.key(KeyCode::Enter);
    assert_eq!(l.exported(answer), Answer::Wait);
    let screen = l.screen();
    assert!(
        screen.contains("✗ nothing dropped · can't export the sessions of `new`, a harness"),
        "{screen}"
    );
    assert!(screen.contains("export them with"), "{screen}");
    assert!(l.index_files() == before);
}

#[test]
fn esc_and_a_click_outside_go_back_from_the_folder() {
    let mut l = Launch::new();
    let modal = l.screen();
    l.key(KeyCode::Enter);
    assert_eq!(l.key(KeyCode::Esc), Answer::Wait);
    assert_eq!(l.screen(), modal);
    l.key(KeyCode::Enter);
    l.screen();
    assert_eq!(l.click_at(0, 0), Answer::Wait);
    assert_eq!(l.screen(), modal);
}

#[test]
fn a_damaged_index_offers_no_export() {
    let mut l = Launch::damaged();
    let before = l.index_files();
    insta::assert_snapshot!(l.screen());
    assert_eq!(l.key(KeyCode::Enter), Answer::Wait);
    assert_eq!(l.key(KeyCode::Char('q')), Answer::Quit);
    assert!(l.index_files() == before);
    assert_eq!(
        l.key(KeyCode::Char('r')),
        Answer::Rebuild("index rebuilt".into())
    );
}

#[test]
fn after_the_rebuild_a_toast_says_where_the_files_went() {
    let mut l = Launch::new();
    let core = l.rebuilt();
    let mut app = App::new(core, AppOptions::from_env(&l.env()));
    app.announce_rebuild("index rebuilt · 2 removed sessions exported to ~/kept".into());
    app.index_event(IndexEvent::Started(Trigger::Open(IndexState::Rebuilt)));
    app.tick();
    assert_eq!(app.screen(), Screen::Splash);
    assert_eq!(app.toast(), None, "not rebuilt yet");

    app.index_event(IndexEvent::Finished(Ok(RescanSummary::default())));
    for _ in 0..10 {
        app.tick();
    }
    assert_eq!(app.screen(), Screen::Start);
    assert_eq!(
        app.toast().map(|t| t.text.as_str()),
        Some("index rebuilt · 2 removed sessions exported to ~/kept")
    );
}

#[test]
fn leaving_the_splash_early_keeps_the_toast_for_the_end_of_the_rebuild() {
    let mut l = Launch::new();
    let core = l.rebuilt();
    let mut app = App::new(core, AppOptions::from_env(&l.env()));
    app.announce_rebuild("index rebuilt".into());
    app.index_event(IndexEvent::Started(Trigger::Open(IndexState::Rebuilt)));
    app.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    app.tick();
    assert_eq!(app.toast(), None);
    app.index_event(IndexEvent::Finished(Ok(RescanSummary::default())));
    app.tick();
    assert_eq!(app.toast().map(|t| t.text.as_str()), Some("index rebuilt"));
}

#[test]
fn an_index_another_aigrep_rebuilt_meanwhile_is_not_announced_as_rebuilt() {
    let mut l = Launch::new();
    drop(l.rebuilt());
    let core = l.rebuilt();
    assert_eq!(core.state(), IndexState::Existing);
    let mut app = App::new(core, AppOptions::from_env(&l.env()));
    app.announce_rebuild("index rebuilt".into());
    app.index_event(IndexEvent::Started(Trigger::Open(IndexState::Existing)));
    app.index_event(IndexEvent::Finished(Ok(RescanSummary::default())));
    app.tick();
    assert_eq!(app.toast(), None);
}

#[test]
fn a_session_that_vanishes_while_the_modal_waits_is_asked_about_before_the_rebuild() {
    let mut l = Launch::new();
    let before = l.index_files();
    let asked = l.at_stake().count();
    assert!(matches!(l.export_to("~/kept"), Answer::Rebuild(_)));
    fs::remove_dir_all(l.home.path().join(".claude/projects")).unwrap();

    assert!(l.prompt.open().unwrap().is_none());
    assert!(l.index_files() == before);
    let now = l.at_stake().count();
    assert!(now > asked);
    let screen = l.screen();
    assert!(
        screen.contains(&format!("rebuilding drops {now} removed sessions")),
        "{screen}"
    );
    assert!(matches!(l.key(KeyCode::Char('r')), Answer::Rebuild(_)));
    assert_eq!(l.rebuilt().state(), IndexState::Rebuilt);
}

#[test]
fn an_index_damaged_while_the_modal_waits_is_asked_about_as_unreadable() {
    let mut l = Launch::new();
    fs::write(l.aigrep_home.path().join("index.db"), "damaged since").unwrap();
    assert!(l.prompt.open().unwrap().is_none());
    assert!(l.screen().contains("Index can't be read"));
    assert!(matches!(l.key(KeyCode::Char('r')), Answer::Rebuild(_)));
    let mut app = App::new(l.rebuilt(), AppOptions::from_env(&l.env()));
    app.announce_rebuild("index rebuilt".into());
    app.index_event(IndexEvent::Started(Trigger::Open(IndexState::StartedOver)));
    l.term.draw(|f| app.draw(f)).unwrap();
    let screen = lines(l.term.backend().buffer()).join("\n");
    assert!(
        screen.contains("index was damaged · rebuilding"),
        "{screen}"
    );
    assert!(!screen.contains("format changed"));
    app.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    app.index_event(IndexEvent::Finished(Ok(RescanSummary::default())));
    app.tick();
    assert_eq!(app.toast().map(|t| t.text.as_str()), Some("index rebuilt"));
}

#[test]
fn an_export_shows_its_progress_and_only_quits_meanwhile() {
    let mut l = Launch::new();
    l.key(KeyCode::Enter);
    assert_eq!(l.key(KeyCode::Enter), Answer::Wait);
    // Nothing is taken from the export before the next tick.
    insta::assert_snapshot!(l.screen());
    for code in [KeyCode::Esc, KeyCode::Char('q'), KeyCode::Enter] {
        assert_eq!(l.key(code), Answer::Wait);
    }
    assert_eq!(l.click_at(0, 0), Answer::Wait);
    assert!(l.screen().contains("writing · 0 of"));
    assert_eq!(l.click("[ctrl-c] quit"), Answer::Quit);
    assert_eq!(l.ctrl('c'), Answer::Quit);
    assert!(matches!(l.exported(Answer::Wait), Answer::Rebuild(_)));
}

#[cfg(unix)]
#[test]
fn sessions_in_a_store_that_cannot_be_read_are_said_to_be() {
    use std::os::unix::fs::PermissionsExt;
    let mut l = Launch::new();
    let projects = l.home.path().join(".claude/projects");
    let chmod = |mode| fs::set_permissions(&projects, fs::Permissions::from_mode(mode)).unwrap();
    chmod(0);
    l.relaunch();
    let screen = l.screen();
    l.key(KeyCode::Enter);
    let export = l.screen();
    chmod(0o755);
    insta::assert_snapshot!(screen);
    assert!(!export.contains("removed session"), "{export}");
}

#[test]
fn the_harnesses_whose_stores_cannot_be_read_are_named_as_far_as_they_fit() {
    let mut l = Launch::new();
    let mut sessions = l.at_stake();
    let unread = |list: &[(HarnessId, usize)]| (list.iter().map(|(_, n)| n).sum(), list.to_vec());
    let mut rows = |list: &[(HarnessId, usize)]| {
        (sessions.unreadable, sessions.unreadable_by_harness) = unread(list);
        let at_stake = AtStake::Sessions(Box::new(sessions.clone()));
        l.prompt = RebuildPrompt::new(l.env(), at_stake, &Config::default(), true);
        let screen = l.screen();
        let at = screen.lines().position(|l| l.contains("unread")).unwrap();
        let row = |i: usize| {
            let line = screen.lines().nth(at + i).unwrap();
            line.trim().trim_matches('│').trim().to_string()
        };
        (row(0), row(1))
    };

    let (chips, why) = rows(&[(HarnessId::Zed, 1)]);
    assert_eq!(chips, "unread      zed  1");
    assert_eq!(
        why,
        "its store can't be read now: fix that first to keep it"
    );

    let many: Vec<_> = HarnessId::ALL.iter().take(8).map(|h| (*h, 1_234)).collect();
    let (chips, why) = rows(&many);
    assert_eq!(
        chips,
        "unread      cla  1,234    cdx  1,234    agy  1,234    cpc  1,234   +4 more"
    );
    assert_eq!(
        why,
        "their stores can't be read now: fix that first to keep them"
    );
}
