//! Seam 2 harness: an `App` over a core opened on the aigrep-core fixtures, drawn with
//! ratatui's `TestBackend`.
#![allow(dead_code)]

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use aigrep::app::{ActionEnv, App, AppOptions, Clipboard, Control, HookEnv, Screen};
use aigrep::config::Config;
use aigrep_core::{Aigrep, Env, Indexer, LiveOptions};
use chrono::{DateTime, TimeZone, Utc};
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::Terminal;
use tempfile::TempDir;

pub const W: u16 = 132;
pub const H: u16 = 40;

/// The prototype's `TODAY` (2026-12-10), at noon UTC.
pub fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 10, 12, 0, 0).unwrap()
}

fn fixture_home(code: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../aigrep-core/tests/fixtures")
        .join(code)
        .join("home")
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let dest = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &dest);
        } else {
            fs::copy(entry.path(), dest).unwrap();
        }
    }
}

/// Adds the core's fixture of the harness `code`.
#[allow(dead_code)]
pub fn add_fixture(home: &Path, code: &str) {
    copy_tree(&fixture_home(code), home);
}

/// Adds the core's `secrets` fixture (session 5555…, project /tmp/vault, planted tokens).
pub fn add_secrets(home: &Path) {
    copy_tree(&fixture_home("secrets"), home);
}

/// Semantic search in a [`Harness`], with the tiny test model of the core's fixtures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Semantic {
    /// No Semantic model.
    Off,
    /// The model installed and every message embedded (a live harness embeds in the background).
    Covered,
    /// Every message embedded but one, in a session indexed after the embedding.
    CatchingUp,
}

/// The core's tiny test model (random weights, the real file formats).
pub fn tiny_model() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../aigrep-core/tests/fixtures/semantic/tiny")
}

/// Writes Claude Code session number `i` in `project`, with one user message `text`.
pub fn add_claude_session(home: &Path, i: usize, project: &str, text: &str) {
    let dir = home
        .join(".claude/projects")
        .join(project.replace('/', "-"));
    fs::create_dir_all(&dir).unwrap();
    let id = format!("{i:08}-0000-4000-8000-000000000000");
    let line = format!(
        concat!(
            r#"{{"type":"user","cwd":"{p}","sessionId":"{id}","gitBranch":"main","#,
            r#""timestamp":"2026-11-{d:02}T10:00:00.000Z","uuid":"u-{i}","#,
            r#""message":{{"role":"user","content":"{t}"}}}}"#
        ),
        p = project,
        id = id,
        d = 1 + i % 28,
        i = i,
        t = text
    );
    fs::write(dir.join(format!("{id}.jsonl")), line + "\n").unwrap();
}

/// An `App` on a private copy of the fixture homes, with a fixed clock, UTC times, truecolor,
/// and every project folder existing but `/tmp/gone` (orphaned).
pub struct Harness {
    pub app: App,
    pub home: TempDir,
    pub aigrep_home: TempDir,
    /// Every project folder the App checked for existence, in order.
    pub checked: Rc<RefCell<Vec<PathBuf>>>,
    term: Terminal<TestBackend>,
}

impl Harness {
    pub fn new() -> Self {
        Self::with_config(Config::default())
    }

    pub fn with_config(config: Config) -> Self {
        Self::sized(config, W, H)
    }

    /// The fixtures plus `n` extra Claude Code sessions mentioning "rate limit", one per
    /// project `/tmp/extra-<i % projects>`.
    pub fn with_sessions(n: usize, projects: usize) -> Self {
        Self::with_sessions_config(n, projects, Config::default())
    }

    /// [`Harness::with_sessions`], launched with `config`.
    pub fn with_sessions_config(n: usize, projects: usize, config: Config) -> Self {
        Self::build(config, W, H, &|home: &Path| {
            for i in 0..n {
                let project = format!("/tmp/extra-{}", i % projects);
                let dir = home
                    .join(".claude/projects")
                    .join(project.replace('/', "-"));
                fs::create_dir_all(&dir).unwrap();
                let id = format!("{i:08}-0000-4000-8000-000000000000");
                let line = format!(
                    concat!(
                        r#"{{"type":"user","cwd":"{p}","sessionId":"{id}","gitBranch":"main","#,
                        r#""timestamp":"2026-11-{d:02}T10:00:00.000Z","uuid":"u-{i}","#,
                        r#""message":{{"role":"user","content":"extra rate limit question {i}"}}}}"#
                    ),
                    p = project,
                    id = id,
                    d = 1 + i % 28,
                    i = i
                );
                fs::write(dir.join(format!("{id}.jsonl")), line + "\n").unwrap();
            }
        })
    }

    /// The fixtures plus the core's `secrets` fixture (session 5555…, project /tmp/vault, with
    /// planted tokens), and these extra environment variables.
    pub fn with_secrets(vars: &[(&str, &str)]) -> Self {
        Self::build_with(
            Config::default(),
            W,
            H,
            &|home: &Path| copy_tree(&fixture_home("secrets"), home),
            vars,
            false,
            Semantic::Off,
        )
    }

    /// [`Harness::with_secrets`] with this config.
    pub fn with_secrets_config(config: Config) -> Self {
        Self::build_with(
            config,
            W,
            H,
            &|home: &Path| copy_tree(&fixture_home("secrets"), home),
            &[],
            false,
            Semantic::Off,
        )
    }

    /// The fixtures plus whatever `extra` writes into the home before indexing.
    pub fn with_home(extra: &dyn Fn(&Path)) -> Self {
        Self::build(Config::default(), W, H, extra)
    }

    pub fn sized(config: Config, w: u16, h: u16) -> Self {
        Self::build(config, w, h, &|_| {})
    }

    /// The fixtures, with these extra environment variables (`SHELL`, `PATH`,
    /// `AIGREP_CD_FILE`, …) seen by the App.
    pub fn with_vars(vars: &[(&str, &str)]) -> Self {
        Self::build_with(Config::default(), W, H, &|_| {}, vars, false, Semantic::Off)
    }

    /// The fixtures with semantic search in the state `semantic`.
    pub fn semantic(semantic: Semantic) -> Self {
        Self::semantic_config(semantic, Config::default())
    }

    /// [`Harness::semantic`], launched with `config`.
    pub fn semantic_config(semantic: Semantic, config: Config) -> Self {
        Self::build_with(config, W, H, &|_| {}, &[], false, semantic)
    }

    /// [`Harness::with_sessions`] with every message embedded.
    pub fn semantic_with_sessions(n: usize) -> Self {
        Self::build_with(
            Config::default(),
            W,
            H,
            &|home: &Path| {
                for i in 0..n {
                    let q = format!("extra rate limit question {i}");
                    add_claude_session(home, i, &format!("/tmp/extra-{}", i % 4), &q);
                }
            },
            &[],
            false,
            Semantic::Covered,
        )
    }

    /// The fixtures plus whatever `extra` writes into the home, every message embedded,
    /// launched with `config`.
    pub fn semantic_with_home(config: Config, extra: &dyn Fn(&Path)) -> Self {
        Self::build_with(config, W, H, extra, &[], false, Semantic::Covered)
    }

    /// No index yet, semantic search on: a background indexer builds the index and embeds it.
    pub fn live_semantic() -> Self {
        Self::build_with(
            Config::default(),
            W,
            H,
            &|_| {},
            &[],
            true,
            Semantic::Covered,
        )
    }

    /// No index yet: the App reads while a background indexer (watching the stores) builds it.
    pub fn live() -> Self {
        Self::build_with(Config::default(), W, H, &|_| {}, &[], true, Semantic::Off)
    }

    /// [`Harness::with_home`] and [`Harness::with_vars`] together.
    pub fn with_home_vars(extra: &dyn Fn(&Path), vars: &[(&str, &str)]) -> Self {
        Self::build_with(Config::default(), W, H, extra, vars, false, Semantic::Off)
    }

    /// The fixtures plus whatever `extra` writes into the home, launched with `config` once the
    /// store files `gone` (relative to the home) were indexed, then deleted: their sessions are
    /// removed ones.
    pub fn with_removed(config: Config, extra: &dyn Fn(&Path), gone: &[&str]) -> Self {
        Self::build_gone(config, W, H, extra, &[], false, Semantic::Off, gone)
    }

    fn build(config: Config, w: u16, h: u16, extra: &dyn Fn(&Path)) -> Self {
        Self::build_with(config, w, h, extra, &[], false, Semantic::Off)
    }

    fn build_with(
        config: Config,
        w: u16,
        h: u16,
        extra: &dyn Fn(&Path),
        vars: &[(&str, &str)],
        live: bool,
        semantic: Semantic,
    ) -> Self {
        Self::build_gone(config, w, h, extra, vars, live, semantic, &[])
    }

    #[allow(clippy::too_many_arguments)]
    fn build_gone(
        config: Config,
        w: u16,
        h: u16,
        extra: &dyn Fn(&Path),
        vars: &[(&str, &str)],
        live: bool,
        semantic: Semantic,
        gone: &[&str],
    ) -> Self {
        // Day grouping and every time shown use the local zone.
        std::env::set_var("TZ", "UTC");
        let home = TempDir::new().unwrap();
        for code in ["cla", "cdx", "opc", "aid"] {
            let src = fixture_home(code);
            if src.is_dir() {
                copy_tree(&src, home.path());
            }
        }
        extra(home.path());
        let aigrep_home = TempDir::new().unwrap();
        let env = Env::new(
            home.path().to_path_buf(),
            home.path().join(".local/share"),
            [(
                "AIGREP_HOME".to_string(),
                aigrep_home.path().display().to_string(),
            )]
            .into_iter()
            .chain(vars.iter().map(|(k, v)| (k.to_string(), v.to_string()))),
        )
        // As the binary does: the index where the config's `[index] location` puts it.
        .with_index_location(config.index.location);
        let config_path = aigrep::config::path(&env);
        if config != Config::default() {
            config.save(&config_path).unwrap();
        }
        let mut core = Aigrep::open(env.clone()).unwrap();
        if !live {
            core.rescan(&mut |_| {}).unwrap();
        }
        if !gone.is_empty() {
            for file in gone {
                fs::remove_file(home.path().join(file)).unwrap();
            }
            core.rescan(&mut |_| {}).unwrap();
        }
        if semantic != Semantic::Off {
            core.install_semantic_model(&tiny_model()).unwrap();
        }
        if semantic != Semantic::Off && !live {
            core.embed_missing(&mut |_, _| {}).unwrap();
        }
        if semantic == Semantic::CatchingUp {
            add_claude_session(
                home.path(),
                0,
                "/tmp/late",
                "a late question nobody embedded",
            );
            core.rescan(&mut |_| {}).unwrap();
        }
        let checked: Rc<RefCell<Vec<PathBuf>>> = Rc::default();
        let options = AppOptions {
            config_path,
            home: env.home().clone(),
            now: Some(now()),
            truecolor: true,
            project_exists: Box::new({
                let checked = checked.clone();
                move |p: &Path| {
                    checked.borrow_mut().push(p.to_path_buf());
                    p != Path::new("/tmp/gone")
                }
            }),
            hook: HookEnv::detect(&env, aigrep_core::hook::Platform::Linux),
            actions: ActionEnv::detect(&env, aigrep_core::hook::Platform::Linux),
            // arboard unless the test sets SSH_CONNECTION (macOS has no display rule).
            clipboard: Clipboard::detect(&env, aigrep_core::hook::Platform::MacOs),
        };
        let app = if live {
            let mut app = App::new(core.reader().unwrap(), options);
            app.attach(Indexer::spawn(core, LiveOptions::default()));
            app
        } else {
            App::new(core, options)
        };
        Harness {
            app,
            home,
            aigrep_home,
            checked,
            term: Terminal::new(TestBackend::new(w, h)).unwrap(),
        }
    }

    /// Draws and ticks (every 20 ms), like the event loop, until `done` holds; false after
    /// `secs`.
    pub fn tick_until(&mut self, secs: u64, mut done: impl FnMut(&mut Self) -> bool) -> bool {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(secs);
        while std::time::Instant::now() < deadline {
            self.draw();
            self.app.tick();
            if done(self) {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        false
    }

    pub fn resize(&mut self, w: u16, h: u16) {
        self.term = Terminal::new(TestBackend::new(w, h)).unwrap();
    }

    pub fn key(&mut self, code: KeyCode) -> Control {
        self.draw();
        self.app.key(KeyEvent::new(code, KeyModifiers::NONE))
    }

    pub fn ctrl(&mut self, c: char) -> Control {
        self.draw();
        self.app
            .key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL))
    }

    /// Presses a single-key shortcut, leaving the Start screen's typing first if need be.
    pub fn shortcut(&mut self, c: char) -> Control {
        if self.app.screen() == Screen::Start && self.app.typing() {
            self.key(KeyCode::Esc);
        }
        self.key(KeyCode::Char(c))
    }

    pub fn chars(&mut self, s: &str) {
        for c in s.chars() {
            self.key(KeyCode::Char(c));
        }
    }

    /// Types a query on the Start screen and runs it.
    pub fn search(&mut self, q: &str) {
        self.chars(q);
        self.key(KeyCode::Enter);
    }

    /// Left click on a cell of the frame drawn last.
    pub fn click(&mut self, x: u16, y: u16) -> Control {
        self.draw();
        self.app.mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: x,
            row: y,
            modifiers: KeyModifiers::NONE,
        })
    }

    /// Clicks the first cell of the first occurrence of `text` on screen.
    pub fn click_text(&mut self, text: &str) -> Control {
        let (x, y) = self
            .find(text)
            .unwrap_or_else(|| panic!("`{text}` is not on screen:\n{}", self.screen()));
        self.click(x, y)
    }

    pub fn draw(&mut self) -> Buffer {
        let app = &mut self.app;
        self.term.draw(|f| app.draw(f)).unwrap();
        self.term.backend().buffer().clone()
    }

    /// The frame as text, one line per row. The index file's size (it depends on when SQLite
    /// checkpoints its WAL) reads `index ▒▒ KB`.
    pub fn screen(&mut self) -> String {
        let buf = self.draw();
        let text = lines(&buf).join("\n");
        let size = regex::Regex::new(r"index \d+(\.\d)? ([KMG]?B) *").unwrap();
        size.replace_all(&text, |c: &regex::Captures| {
            pad(format!("index ▒▒ {}", &c[2]), &c[0])
        })
        .into_owned()
    }

    pub fn find(&mut self, text: &str) -> Option<(u16, u16)> {
        let buf = self.draw();
        for (y, line) in lines(&buf).iter().enumerate() {
            if let Some(byte) = line.find(text) {
                let x = line[..byte].chars().count();
                return Some((x as u16, y as u16));
            }
        }
        None
    }

    pub fn row(&mut self, y: u16) -> String {
        let buf = self.draw();
        lines(&buf)[y as usize].clone()
    }
}

/// `out` padded with spaces to the width of the text it replaces, so the columns after it stay put.
fn pad(mut out: String, replaced: &str) -> String {
    while out.chars().count() < replaced.chars().count() {
        out.push(' ');
    }
    out
}

pub fn lines(buf: &Buffer) -> Vec<String> {
    let area = buf.area;
    (0..area.height)
        .map(|y| {
            (0..area.width)
                .map(|x| buf[(x, y)].symbol().to_string())
                .collect::<String>()
        })
        .collect()
}

// ---------- Settings ----------

/// The `config.toml` the Harness's App saves to (empty when there is none).
pub fn config_text(h: &Harness) -> String {
    fs::read_to_string(h.aigrep_home.path().join("config.toml")).unwrap_or_default()
}

/// The frame with the temporary `AIGREP_HOME` shown as `$AIGREP_HOME` (the box border keeps
/// its width).
pub fn stable_screen(h: &mut Harness) -> String {
    let screen = h.screen();
    let dir = h.aigrep_home.path().display().to_string();
    let name = "$AIGREP_HOME";
    let delta = dir.chars().count() as isize - name.chars().count() as isize;
    let from = format!("{dir}/config.toml ├");
    let to = format!("{name}/config.toml ├");
    screen
        .lines()
        .map(|l| match l.find(&from) {
            None => l.to_string(),
            Some(at) => {
                let rest = &l[at + from.len()..];
                let rest: String = if delta >= 0 {
                    "─".repeat(delta as usize) + rest
                } else {
                    rest.chars().skip((-delta) as usize).collect()
                };
                format!("{}{to}{rest}", &l[..at])
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The text of the selected setting's row (the one marked `▸`).
pub fn selected_row(h: &mut Harness) -> String {
    let screen = h.screen();
    screen
        .lines()
        .find(|l| l.contains("▸ "))
        .unwrap_or_else(|| panic!("no selected row:\n{screen}"))
        .to_string()
}
