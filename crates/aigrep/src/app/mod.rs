//! The TUI state machine (ported from aikill's `AppState`, shaped by the prototype's
//! `onKey`/`act`/`press`). It takes key, mouse and tick events, owns the modal stack, runs
//! queries through the core facade, and is drawn by [`crate::ui`].
//!
//! Adding a screen: a [`Screen`] variant, its keys in [`App::key`], a `ui::<screen>::draw`
//! dispatched from `ui::draw`, and its hints in `ui::chrome::hints`. Adding a modal: a [`Modal`]
//! variant, its keys in [`App::modal_key`], and its body in `ui::modals`.

mod actions;
mod exit;
mod launch;
mod live;
mod reader;
mod results;
mod searches;
mod sources;
mod split;
pub(crate) mod timeline;
mod tree;

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use aigrep_core::{
    Aigrep, Error, Grouping, HarnessId, IndexStats, MatchMode, Message, Query, SessionKey, Sort,
};
use chrono::{DateTime, Utc};
use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::Frame;

pub use actions::{Clipboard, ExportState, RevealPreview, EXPORT_ROWS};
pub use exit::{Effect, HookEnv};
pub use launch::{harness_name, ActionEnv, PendingResume};
pub use live::Live;
pub use reader::Reader;
pub use results::{group_key, session_key, Outcome, Row, Shape, MORE};
pub use sources::Watch;
pub use split::{FacetRow, Pick, PickLabel, Split, SplitFocus};
pub use timeline::{Day, Timeline};
pub use tree::{Tree, TreeRow};

use crate::config::{Config, StoredSearch};
use crate::theme::{Palette, ThemeMode};
use crate::ui::hit::HitRegistry;

/// The query run when the user searches with an empty box.
pub const DEFAULT_QUERY: &str = "rate limit after:90d";

/// The prototype's `try` suggestions.
const TRY: [(&str, MatchMode); 5] = [
    ("rate limit after:90d", MatchMode::Literal),
    ("\"retry storm\" role:agent", MatchMode::Literal),
    ("kubeconfig harness:cdx", MatchMode::Literal),
    ("migration project:billing-api", MatchMode::Literal),
    ("panic!\\(.*\\)", MatchMode::Regex),
];

/// Ticks are 120 ms apart (the prototype's interval); a toast lasts ~2.6 s.
pub const TICK_MS: u64 = 120;
const TOAST_TICKS: u64 = 22;

/// What the event loop does after an event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    Continue,
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    /// The big search box, shown when there is no query.
    Start,
    /// Layout 1.
    Results,
    /// Indexing progress: first run, rebuild and `ctrl-r`.
    Splash,
    /// Layout 2: facets, hits and a live transcript.
    Split,
    /// The harness table (`i`).
    Sources,
    /// The transcript reader (`v`/`space` on a hit).
    Reader,
    /// Layout 3: harness › project › session › hit, the project panel, saved searches.
    Tree,
    /// Layout 4.
    Timeline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modal {
    Help,
    Quit,
    /// One-time setup of the shell hook, offered by `enter`.
    Hook,
    /// `r`: the command and folder, then resume here or in a new pane.
    Resume,
    /// A hit whose project folder is gone: `npx aikill`, copy path, resume in `~`.
    Orphan,
    /// `x`: export the session to Markdown.
    Export,
    /// `R`: the warning before showing a redacted secret.
    Reveal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Good,
    Warn,
    Info,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Toast {
    pub text: String,
    pub kind: ToastKind,
    until: u64,
}

/// What a click on a registered region does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Click {
    GoHome,
    ToggleTheme,
    CycleAccent,
    FocusQuery,
    Mode(MatchMode),
    Semantic,
    /// Acts as if the key was pressed (hint row and modal keys).
    Press(KeyCode),
    /// A Results row, by index into [`App::rows`].
    Row(usize),
    /// A Start suggestion, by index into [`App::suggestions`].
    Suggestion(usize),
    /// `1`–`4` or `i` from the Start screen's "browse everything" line.
    Browse(char),
    /// A status-bar stat: the layout (`1`–`4`) or `i` it opens.
    Stat(char),
    ToggleHarness(HarnessId),
    /// A Sources row, by index into [`App::sources`].
    SourceRow(usize),
    /// A hit in the reader's hit map, by index into [`Reader::hits`].
    ReaderHit(usize),
    /// A Split facet, by index into [`App::facet_picks`].
    Facet(usize),
    /// A Split hit, by index into [`App::split_hits`].
    SplitHit(usize),
    /// A Tree row, by index into [`App::tree_rows`].
    TreeRow(usize),
    /// A saved search (by index into the config's `saved`) to load.
    LoadSaved(usize),
    /// A recent search (by index into the config's `recent`) to load.
    LoadRecent(usize),
    /// A Timeline block (day, session on that day); a day label is session 0.
    TimelineBlock(usize, usize),
    /// A shell tab of the hook modal, by index.
    HookShell(usize),
    /// An export modal option, by row: selects and toggles it.
    ExportOption(usize),
    CloseModal,
    /// Swallows the click (a modal's body).
    Nothing,
}

/// A suggestion on the Start screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestion {
    pub column: SuggestionColumn,
    pub query: String,
    pub mode: MatchMode,
    /// Recent searches: when, e.g. `2h`, `yday`, `3d`.
    pub when: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SuggestionColumn {
    Try,
    Saved,
    Recent,
}

/// What the `App` needs from the outside world, injected so tests can pin it.
pub struct AppOptions {
    pub config_path: PathBuf,
    /// Shown as `~` in paths.
    pub home: PathBuf,
    /// A fixed clock (tests); `None` uses the real one.
    pub now: Option<DateTime<Utc>>,
    pub truecolor: bool,
    /// Whether a project folder still exists (orphans show `✗ folder deleted`).
    pub project_exists: Box<dyn Fn(&Path) -> bool>,
    pub hook: HookEnv,
    pub actions: ActionEnv,
    /// How copies reach the clipboard.
    pub clipboard: Clipboard,
}

impl AppOptions {
    /// The real environment.
    pub fn from_env(env: &aigrep_core::Env) -> Self {
        AppOptions {
            config_path: crate::config::path_in(&env.config_dir()),
            home: env.home().clone(),
            now: None,
            truecolor: crate::theme::truecolor_supported(),
            project_exists: Box::new(|p: &Path| p.is_dir()),
            hook: HookEnv::detect(env, aigrep_core::hook::Platform::current()),
            actions: ActionEnv::detect(env, aigrep_core::hook::Platform::current()),
            clipboard: Clipboard::detect(env, aigrep_core::hook::Platform::current()),
        }
    }
}

pub struct App {
    pub(crate) core: Aigrep,
    pub(crate) opts: AppOptions,
    pub(crate) config: Config,
    pub(crate) screen: Screen,
    pub(crate) modals: Vec<Modal>,
    pub(crate) query: String,
    pub(crate) mode: MatchMode,
    pub(crate) focus: bool,
    pub(crate) sort: Sort,
    pub(crate) grouping: Grouping,
    pub(crate) outcome: Outcome,
    pub(crate) search_secs: f64,
    pub(crate) shape: Shape,
    /// The selected Results row; `None` picks the first hit row.
    pub(crate) sel: Option<usize>,
    /// First visible Results row (kept in view by the draw pass).
    pub(crate) scroll: usize,
    /// The highlighted Start suggestion.
    pub(crate) sug: Option<usize>,
    pub(crate) toast: Option<Toast>,
    pub(crate) tick: u64,
    pub(crate) stats: IndexStats,
    pub(crate) indexed_at: DateTime<Utc>,
    pub(crate) hits: HitRegistry,
    pub(crate) reader: Option<Reader>,
    pub(crate) split: Split,
    pub(crate) timeline: Timeline,
    pub(crate) tree: Tree,
    context: Option<(SessionKey, Vec<Message>)>,
    pub(crate) live: Live,
    exit: exit::ExitState,
    /// The session the resume or orphan modal is about.
    target: Option<launch::Target>,
    /// Whether each project folder exists: every indexed project is checked once at startup.
    exists: RefCell<HashMap<PathBuf, bool>>,
    /// [`App::project_info`]'s cache, by path; cleared when the indexer commits.
    project_cache: RefCell<Option<HashMap<PathBuf, aigrep_core::ProjectInfo>>>,
    /// [`App::checked_out`]'s cache.
    heads: RefCell<HashMap<PathBuf, Option<String>>>,
    acts: actions::ActionState,
    pub(crate) src: sources::SourcesState,
}

impl App {
    pub fn new(core: Aigrep, opts: AppOptions) -> Self {
        let config = Config::load(&opts.config_path);
        let stats = core.stats().unwrap_or_default();
        let indexed_at = opts.now.unwrap_or_else(Utc::now);
        let mut app = App {
            core,
            opts,
            config,
            screen: Screen::Start,
            modals: vec![],
            query: String::new(),
            mode: MatchMode::Literal,
            focus: false,
            sort: Sort::Relevance,
            grouping: Grouping::Harness,
            outcome: Outcome::Empty,
            search_secs: 0.0,
            shape: Shape::default(),
            sel: None,
            scroll: 0,
            sug: None,
            toast: None,
            tick: 0,
            stats,
            indexed_at,
            hits: HitRegistry::default(),
            reader: None,
            split: Split::default(),
            timeline: Timeline::default(),
            tree: Tree::default(),
            context: None,
            live: Live::default(),
            exit: Default::default(),
            target: None,
            exists: RefCell::default(),
            project_cache: RefCell::default(),
            heads: RefCell::default(),
            acts: Default::default(),
            src: sources::SourcesState::default(),
        };
        app.check_projects();
        app
    }

    pub fn draw(&mut self, frame: &mut Frame) {
        crate::ui::draw(self, frame);
    }

    pub fn palette(&self) -> Palette {
        Palette::new(
            self.config.ui.theme,
            self.config.ui.accent,
            self.opts.truecolor,
        )
    }

    pub fn now(&self) -> DateTime<Utc> {
        self.opts.now.unwrap_or_else(Utc::now)
    }

    pub fn screen(&self) -> Screen {
        self.screen
    }

    pub fn modal(&self) -> Option<Modal> {
        self.modals.last().copied()
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn mode(&self) -> MatchMode {
        self.mode
    }

    pub fn toast(&self) -> Option<&Toast> {
        self.toast.as_ref()
    }

    pub fn outcome(&self) -> &Outcome {
        &self.outcome
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    /// The exit line printed after the TUI closes.
    pub fn summary(&self) -> String {
        if let Some(r) = &self.exit.resume {
            return r.line.clone();
        }
        let (hits, sessions) = self
            .outcome
            .results()
            .map_or((0, 0), |r| (r.hit_count, r.session_count));
        format!(
            "aigrep · {} in {} · {}",
            plural(hits, "hit"),
            plural(sessions, "session"),
            self.summary_tail()
        )
    }

    /// Whether a project folder exists, as checked at startup (a project first seen later is
    /// checked once, then remembered).
    pub(crate) fn project_exists(&self, p: &Path) -> bool {
        if let Some(&e) = self.exists.borrow().get(p) {
            return e;
        }
        let e = (self.opts.project_exists)(p);
        self.exists.borrow_mut().insert(p.to_path_buf(), e);
        e
    }

    /// `~/…` for paths under the home directory.
    pub(crate) fn display_path(&self, p: &Path) -> String {
        match p.strip_prefix(&self.opts.home) {
            Ok(rest) if rest.as_os_str().is_empty() => "~".into(),
            Ok(rest) => format!("~/{}", rest.display()),
            Err(_) => p.display().to_string(),
        }
    }

    // ---------- events ----------

    pub fn tick(&mut self) {
        self.tick += 1;
        self.pump();
        self.sources_tick();
        self.fill_hits();
        if self.toast.as_ref().is_some_and(|t| self.tick >= t.until) {
            self.toast = None;
        }
    }

    pub fn mouse(&mut self, ev: MouseEvent) -> Control {
        let control = self.mouse_event(ev);
        self.sync_reveal();
        self.fill_hits();
        control
    }

    fn mouse_event(&mut self, ev: MouseEvent) -> Control {
        match ev.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                match self.hits.hit(ev.column as i32, ev.row as i32) {
                    Some(click) => return self.click(click),
                    None => self.focus = false,
                }
            }
            MouseEventKind::ScrollDown if self.modals.is_empty() => {
                return self.key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE))
            }
            MouseEventKind::ScrollUp if self.modals.is_empty() => {
                return self.key(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE))
            }
            _ => {}
        }
        Control::Continue
    }

    fn click(&mut self, click: Click) -> Control {
        match click {
            Click::GoHome => self.go_home(),
            Click::ToggleTheme => self.toggle_theme(),
            Click::CycleAccent => self.cycle_accent(),
            Click::FocusQuery => self.focus = true,
            Click::Mode(m) => self.set_mode(m),
            Click::Semantic => self.semantic_toast(),
            Click::Press(code) => {
                return self.key(KeyEvent::new(code, KeyModifiers::NONE));
            }
            Click::Row(i) => {
                let rows = self.rows();
                let Some(&row) = rows.get(i) else {
                    return Control::Continue;
                };
                if self.selected() == Some(i) {
                    match row {
                        Row::Group { .. } | Row::Session { .. } => self.toggle_fold(row),
                        Row::More { g, .. } => self.load_more(g),
                        Row::Hit { .. } => {}
                    }
                } else {
                    self.sel = Some(i);
                }
            }
            Click::Suggestion(i) => {
                if let Some(s) = self.suggestions().get(i).cloned() {
                    self.search(&s.query, s.mode);
                }
            }
            Click::Browse(k) => self.browse(k),
            Click::Stat(k) => self.open_layout(k),
            Click::ToggleHarness(h) => self.toggle_facet("harness", h.code()),
            Click::SourceRow(i) => self.src.sel = i,
            Click::ReaderHit(i) => {
                if let Some(r) = &mut self.reader {
                    r.go_to_hit(i);
                }
            }
            Click::Facet(i) => {
                self.split.focus = SplitFocus::Facets;
                self.split.facet_sel = i;
                self.apply_facet();
            }
            Click::SplitHit(i) => {
                self.split.focus = SplitFocus::Hits;
                self.split.sel = i;
            }
            Click::TreeRow(i) => self.click_tree_row(i),
            Click::LoadSaved(i) => {
                if let Some(s) = self.config.saved.get(i).cloned() {
                    self.load_query(&s);
                }
            }
            Click::LoadRecent(i) => {
                if let Some(s) = self.config.recent.get(i).cloned() {
                    self.load_query(&s);
                }
            }
            Click::TimelineBlock(day, blk) => {
                self.timeline.day = day;
                self.timeline.blk = blk;
            }
            Click::HookShell(i) => self.select_hook_tab(i),
            Click::ExportOption(i) => self.select_export_row(i),
            Click::CloseModal => {
                self.modals.pop();
            }
            Click::Nothing => {}
        }
        Control::Continue
    }

    pub fn key(&mut self, ev: KeyEvent) -> Control {
        let control = self.key_event(ev);
        self.sync_reveal();
        self.fill_hits();
        control
    }

    fn key_event(&mut self, ev: KeyEvent) -> Control {
        if ev.kind == KeyEventKind::Release {
            return Control::Continue;
        }
        let ctrl = ev.modifiers.contains(KeyModifiers::CONTROL);
        if ctrl && ev.code == KeyCode::Char('c') {
            return Control::Quit;
        }
        if ctrl && ev.code == KeyCode::Char('r') {
            self.replay_splash();
            return Control::Continue;
        }
        if let Some(modal) = self.modal() {
            return self.modal_key(modal, ev.code);
        }
        if ctrl && ev.code == KeyCode::Char('s') {
            self.save_search();
            return Control::Continue;
        }
        match self.screen {
            Screen::Start => self.start_key(ev.code, ctrl),
            Screen::Splash => {
                if matches!(ev.code, KeyCode::Esc | KeyCode::Enter) {
                    self.leave_splash();
                }
            }
            Screen::Reader => self.reader_key(ev.code),
            _ if self.focus => self.query_key(ev.code, ctrl),
            Screen::Results => self.results_key(ev.code),
            Screen::Split => self.split_key(ev.code),
            Screen::Tree => self.tree_key(ev.code),
            Screen::Timeline => self.timeline_key(ev.code),
            Screen::Sources => self.sources_key(ev.code),
        }
        Control::Continue
    }

    fn modal_key(&mut self, modal: Modal, code: KeyCode) -> Control {
        if code == KeyCode::Esc {
            self.modals.pop();
            return Control::Continue;
        }
        match (modal, code) {
            (Modal::Help, KeyCode::Char('?' | 'q')) => {
                self.modals.pop();
            }
            (Modal::Quit, KeyCode::Char('q') | KeyCode::Enter) => return Control::Quit,
            (Modal::Hook, code) => self.hook_key(code),
            (Modal::Resume, code) => return self.resume_key(code),
            (Modal::Orphan, code) => return self.orphan_key(code),
            (Modal::Export, code) => self.export_key(code),
            (Modal::Reveal, KeyCode::Enter) => self.reveal_confirm(),
            _ => {}
        }
        Control::Continue
    }

    fn start_key(&mut self, code: KeyCode, ctrl: bool) {
        let n = self.suggestions().len();
        match code {
            KeyCode::Enter => {
                if let Some(s) = self.sug.and_then(|i| self.suggestions().get(i).cloned()) {
                    self.search(&s.query, s.mode);
                } else {
                    let q = if self.query.trim().is_empty() {
                        self.default_query()
                    } else {
                        self.query.clone()
                    };
                    self.search(&q, self.mode);
                }
            }
            KeyCode::Down if n > 0 => self.sug = Some(self.sug.map_or(0, |i| (i + 1) % n)),
            KeyCode::Up if n > 0 => {
                self.sug = Some(match self.sug {
                    None | Some(0) => n - 1,
                    Some(i) => i - 1,
                })
            }
            KeyCode::Tab => self.cycle_mode(),
            KeyCode::Backspace => {
                self.query.pop();
                self.sug = None;
                self.run();
            }
            KeyCode::Char('u') if ctrl => self.clear_query(),
            KeyCode::Esc => self.clear_query(),
            KeyCode::Char(c) if self.query.is_empty() && matches!(c, '1'..='4' | 'i') => {
                self.browse(c)
            }
            KeyCode::Char('?') if self.query.is_empty() => self.modals.push(Modal::Help),
            KeyCode::Char(c) if !ctrl => {
                self.query.push(c);
                self.sug = None;
                self.run();
            }
            _ => {}
        }
    }

    fn query_key(&mut self, code: KeyCode, ctrl: bool) {
        match code {
            KeyCode::Esc | KeyCode::Enter if self.query.trim().is_empty() => self.go_home(),
            KeyCode::Enter => {
                self.focus = false;
                self.remember_search();
            }
            KeyCode::Esc | KeyCode::Down => self.focus = false,
            KeyCode::Tab => self.cycle_mode(),
            KeyCode::Backspace => {
                self.query.pop();
                self.sel = None;
                self.tree.sel = None;
                self.run();
            }
            KeyCode::Char('u') if ctrl => {
                self.query.clear();
                self.sel = None;
                self.tree.sel = None;
                self.run();
            }
            KeyCode::Char(c) if !ctrl => {
                self.query.push(c);
                self.sel = None;
                self.tree.sel = None;
                self.run();
            }
            _ => {}
        }
    }

    fn results_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Char('/') => self.focus = true,
            KeyCode::Enter => self.cd(),
            KeyCode::Char('r') => self.resume(),
            KeyCode::Char('e') => self.open_editor(),
            KeyCode::Char('o') => self.open_pane(),
            KeyCode::Tab => self.cycle_mode(),
            KeyCode::Char('t') => self.toggle_theme(),
            KeyCode::Char('T') => self.cycle_accent(),
            KeyCode::Char('?') => self.modals.push(Modal::Help),
            KeyCode::Char('q') => self.modals.push(Modal::Quit),
            KeyCode::Char(c @ ('1'..='4' | 'i')) => self.open_layout(c),
            KeyCode::Esc => {
                if self.query.trim().is_empty() {
                    self.go_home();
                }
            }
            KeyCode::Char('s') => {
                self.sort = match self.sort {
                    Sort::Relevance => Sort::Newest,
                    Sort::Newest => Sort::Oldest,
                    Sort::Oldest => Sort::Relevance,
                };
                self.run();
                let name = sort_name(self.sort);
                self.show_toast(&format!("sort · {name}"), ToastKind::Info);
            }
            KeyCode::Char('g') => {
                self.grouping = match self.grouping {
                    Grouping::Harness => Grouping::Project,
                    Grouping::Project => Grouping::Day,
                    Grouping::Day => Grouping::None,
                    Grouping::None => Grouping::Harness,
                };
                self.sel = None;
                self.shape.fold.clear();
                self.run();
            }
            KeyCode::Down | KeyCode::Char('j') => self.move_sel(1),
            KeyCode::Up | KeyCode::Char('k') => self.move_sel(-1),
            KeyCode::Char('n') => self.jump_hit(1),
            KeyCode::Char('N') => self.jump_hit(-1),
            KeyCode::Left | KeyCode::Char('h') => self.fold_left(),
            KeyCode::Right | KeyCode::Char('l') => self.unfold_right(),
            KeyCode::Char('v' | ' ') => self.open_reader(),
            KeyCode::Char('y') => self.copy_path(),
            KeyCode::Char('c') => self.copy_code(),
            KeyCode::Char('p') => self.copy_prompt(),
            KeyCode::Char('x') => self.open_export(),
            KeyCode::Char('R') => self.toggle_reveal(),
            KeyCode::Char('f') => {
                self.screen = Screen::Split;
                self.split.focus = SplitFocus::Facets;
            }
            _ => {}
        }
    }

    /// `↑↓`/`j k` by day, `←→`/`h l` by session; the rest acts like Results.
    fn timeline_key(&mut self, code: KeyCode) {
        let days = self.timeline_days();
        match code {
            KeyCode::Down | KeyCode::Char('j') => self.timeline.move_day(&days, 1),
            KeyCode::Up | KeyCode::Char('k') => self.timeline.move_day(&days, -1),
            KeyCode::Right | KeyCode::Char('l') => self.timeline.move_blk(&days, 1),
            KeyCode::Left | KeyCode::Char('h') => self.timeline.move_blk(&days, -1),
            KeyCode::Char('n' | 'N') => {}
            _ => self.results_key(code),
        }
    }

    fn reader_key(&mut self, code: KeyCode) {
        let Some(r) = &mut self.reader else {
            self.screen = Screen::Results;
            return;
        };
        let page = reader::PAGE as isize;
        match code {
            KeyCode::Char('n') => r.step_hit(1),
            KeyCode::Char('N') => r.step_hit(-1),
            KeyCode::Down | KeyCode::Char('j') => r.scroll_by(1),
            KeyCode::Up | KeyCode::Char('k') => r.scroll_by(-1),
            KeyCode::PageDown | KeyCode::Char(' ') => r.scroll_by(page),
            KeyCode::PageUp => r.scroll_by(-page),
            KeyCode::Home => r.scroll_by(isize::MIN / 2),
            KeyCode::End => r.scroll_by(isize::MAX / 2),
            KeyCode::Esc => self.close_reader(),
            KeyCode::Enter => self.cd(),
            KeyCode::Char('r') => self.resume(),
            KeyCode::Char('e') => self.open_editor(),
            KeyCode::Char('o') => self.open_pane(),
            KeyCode::Char('t') => self.toggle_theme(),
            KeyCode::Char('T') => self.cycle_accent(),
            KeyCode::Char('?') => self.modals.push(Modal::Help),
            KeyCode::Char('q') => self.modals.push(Modal::Quit),
            KeyCode::Char('y') => self.copy_path(),
            KeyCode::Char('c') => self.copy_code(),
            KeyCode::Char('p') => self.copy_prompt(),
            KeyCode::Char('x') => self.open_export(),
            KeyCode::Char('R') => self.toggle_reveal(),
            _ => {}
        }
    }

    /// Opens the reader on the selected hit's session, at that hit (the prototype's
    /// `openReader`).
    fn open_reader(&mut self) {
        let Some((g, s, h)) = self.current() else {
            return;
        };
        self.reader = Some(self.reader_at(g, s, h, self.screen));
        self.screen = Screen::Reader;
    }

    /// A reader on a result session at hit `h`, with every hit of the session for `n`/`N`
    /// (a capped query keeps only the first few).
    pub(crate) fn reader_at(&self, g: usize, s: usize, h: usize, prev: Screen) -> Reader {
        let sr = &self.outcome.groups()[g].sessions[s];
        let transcript = self.core.transcript(&sr.session.key).unwrap_or_default();
        if sr.hits.len() >= sr.hit_count {
            return Reader::new(sr, h, transcript, prev);
        }
        let mut full = sr.clone();
        full.hits = self
            .core
            .session_hits(&sr.session.key, &self.search_query())
            .unwrap_or_else(|_| sr.hits.clone());
        Reader::new(&full, h, transcript, prev)
    }

    /// The query as last run.
    fn search_query(&self) -> Query {
        Query::new(self.query.clone(), self.mode)
            .with_sort(self.sort)
            .with_grouping(self.grouping)
    }

    /// Loads the hits of the shown sessions that a capped query listed past its hit budget
    /// (their `hits` empty): unfolded Results and Tree sessions, and the current one.
    fn fill_hits(&mut self) {
        let Outcome::Hits(results) = &self.outcome else {
            return;
        };
        let mut want: Vec<(usize, usize)> = match self.screen {
            Screen::Results => self
                .rows()
                .into_iter()
                .filter_map(|r| match r {
                    Row::Session {
                        g,
                        s,
                        folded: false,
                    } => Some((g, s)),
                    _ => None,
                })
                .collect(),
            Screen::Tree => self
                .tree_rows()
                .into_iter()
                .filter_map(|r| match r {
                    TreeRow::Session { g, s, open: true } => Some((g, s)),
                    _ => None,
                })
                .collect(),
            _ => vec![],
        };
        want.extend(self.current().map(|(g, s, _)| (g, s)));
        want.retain(|&(g, s)| {
            let sr = &results.groups[g].sessions[s];
            sr.hits.is_empty() && sr.hit_count > 0
        });
        if want.is_empty() {
            return;
        }
        let query = self.search_query();
        for (g, s) in want {
            let key = self.outcome.groups()[g].sessions[s].session.key.clone();
            let mut hits = self.core.session_hits(&key, &query).unwrap_or_default();
            hits.truncate(aigrep_core::HITS_PER_SESSION);
            if let Outcome::Hits(r) = &mut self.outcome {
                r.groups[g].sessions[s].hits = hits;
            }
        }
    }

    /// `esc`: back to the layout the reader was opened from.
    fn close_reader(&mut self) {
        if let Some(r) = self.reader.take() {
            self.screen = r.prev;
        }
    }

    pub fn reader(&self) -> Option<&Reader> {
        self.reader.as_ref()
    }

    // ---------- actions ----------

    fn show_toast(&mut self, text: &str, kind: ToastKind) {
        self.toast = Some(Toast {
            text: text.into(),
            kind,
            until: self.tick + TOAST_TICKS,
        });
    }

    fn semantic_toast(&mut self) {
        self.show_toast(
            "semantic search is off · enable with aig index --semantic",
            ToastKind::Warn,
        );
    }

    fn toggle_theme(&mut self) {
        self.config.ui.theme = self.config.ui.theme.toggled();
        self.save_config();
    }

    fn cycle_accent(&mut self) {
        self.config.ui.accent = self.config.ui.accent.next();
        self.save_config();
    }

    /// Writes the config; a warn toast (and `false`) when it can't.
    fn save_config(&mut self) -> bool {
        match self.config.save(&self.opts.config_path) {
            Ok(()) => true,
            Err(e) => {
                self.show_toast(&format!("couldn't save config · {e}"), ToastKind::Warn);
                false
            }
        }
    }

    fn set_mode(&mut self, mode: MatchMode) {
        self.mode = mode;
        self.sel = None;
        self.tree.sel = None;
        self.run();
    }

    fn cycle_mode(&mut self) {
        self.set_mode(match self.mode {
            MatchMode::Literal => MatchMode::Regex,
            MatchMode::Regex => MatchMode::Fuzzy,
            MatchMode::Fuzzy => MatchMode::Literal,
        });
    }

    fn clear_query(&mut self) {
        self.query.clear();
        self.sug = None;
        self.run();
    }

    fn default_query(&self) -> String {
        self.config
            .recent
            .first()
            .map_or_else(|| DEFAULT_QUERY.to_string(), |s| s.query.clone())
    }

    /// Runs `q` and shows the results (the prototype's `search`).
    fn search(&mut self, q: &str, mode: MatchMode) {
        self.query = q.to_string();
        self.mode = mode;
        self.screen = Screen::Results;
        self.focus = false;
        self.sel = None;
        self.sug = None;
        self.split.sel = 0;
        self.tree.sel = None;
        self.run();
        self.remember_search();
    }

    /// `1`–`4`/`i` with an empty query: the default query in that layout.
    fn browse(&mut self, k: char) {
        if self.query.trim().is_empty() {
            self.query = self.default_query();
        }
        self.sel = None;
        self.tree.sel = None;
        self.sug = None;
        self.run();
        self.open_layout(k);
    }

    /// Opens a layout (`1`–`4`) or Sources (`i`).
    fn open_layout(&mut self, k: char) {
        self.screen = match k {
            'i' => return self.open_sources(),
            '2' => Screen::Split,
            '3' => Screen::Tree,
            '4' => {
                self.select_top_session();
                Screen::Timeline
            }
            _ => Screen::Results,
        };
    }

    // ---------- Timeline ----------

    /// The Timeline's day rows for the current results.
    pub fn timeline_days(&self) -> Vec<Day> {
        timeline::days(self.outcome.groups(), self.now())
    }

    /// Selects the most relevant session in the Timeline (the prototype opens on `DEF[0]`).
    fn select_top_session(&mut self) {
        let groups = self.outcome.groups();
        let top = groups
            .iter()
            .enumerate()
            .flat_map(|(g, gr)| {
                gr.sessions
                    .iter()
                    .enumerate()
                    .map(move |(s, sr)| (g, s, sr))
            })
            .fold(
                None,
                |best: Option<(usize, usize, f32)>, (g, s, sr)| match best {
                    Some((_, _, r)) if r >= sr.relevance => best,
                    _ => Some((g, s, sr.relevance)),
                },
            );
        self.timeline = Timeline::default();
        if let Some((g, s, _)) = top {
            let days = self.timeline_days();
            self.timeline.select(&days, g, s);
        }
    }

    fn go_home(&mut self) {
        self.screen = Screen::Start;
        self.query.clear();
        self.focus = false;
        self.sug = None;
        self.modals.clear();
        self.run();
    }

    /// Re-runs the query after any change to its text, mode, sort or grouping.
    fn run(&mut self) {
        let started = Instant::now();
        self.split.facets = None;
        let query = self.search_query();
        self.outcome = if !has_query(&self.query, self.mode) {
            Outcome::Empty
        } else {
            match self.core.search_at(&query, self.now()) {
                Ok(r) => Outcome::Hits(r),
                Err(Error::InvalidRegex(e)) => Outcome::Error(regex_error(&e)),
                Err(e) => Outcome::Error(e.to_string()),
            }
        };
        self.search_secs = if self.opts.now.is_some() {
            0.0
        } else {
            started.elapsed().as_secs_f64()
        };
    }

    /// Rewrites the query with `key:value` toggled (the prototype's `toggleFacet`).
    fn toggle_facet(&mut self, key: &str, value: &str) {
        self.query = toggle_facet(&self.query, key, value);
        self.sel = None;
        self.tree.sel = None;
        self.split.sel = 0;
        self.run();
    }

    // ---------- Results rows ----------

    pub fn rows(&self) -> Vec<Row> {
        self.shape.rows(self.outcome.groups(), self.grouping)
    }

    /// The effective selection: the chosen row, else the first hit row.
    pub fn selected(&self) -> Option<usize> {
        let rows = self.rows();
        if rows.is_empty() {
            return None;
        }
        Some(match self.sel {
            Some(s) => s.min(rows.len() - 1),
            None => rows
                .iter()
                .position(|r| matches!(r, Row::Hit { .. }))
                .unwrap_or(0),
        })
    }

    /// The hit the selection points at, as (group, session, hit) (the prototype's `cur`).
    pub fn current(&self) -> Option<(usize, usize, usize)> {
        if self.screen == Screen::Split {
            return self.split_current();
        }
        if self.screen == Screen::Timeline {
            let (g, s) = self.timeline.current(&self.timeline_days())?;
            return Some((g, s, 0));
        }
        if self.screen == Screen::Tree {
            let rows = self.tree_rows();
            return rows.get(self.tree.selected(&rows)?)?.session();
        }
        let rows = self.rows();
        let row = *rows.get(self.selected()?)?;
        let groups = self.outcome.groups();
        match row {
            Row::Hit { g, s, h } => Some((g, s, h)),
            Row::Session { g, s, .. } => Some((g, s, 0)),
            Row::Group { g, .. } => (!groups[g].sessions.is_empty()).then_some((g, 0, 0)),
            Row::More { g, .. } => {
                let shown = self.shape.shown(&groups[g], self.grouping);
                Some((g, shown.saturating_sub(1), 0))
            }
        }
    }

    fn move_sel(&mut self, d: isize) {
        let n = self.rows().len();
        if let Some(s) = self.selected() {
            self.sel = Some((s as isize + d).clamp(0, n as isize - 1) as usize);
        }
    }

    fn jump_hit(&mut self, d: isize) {
        let rows = self.rows();
        let Some(mut i) = self.selected().map(|s| s as isize) else {
            return;
        };
        loop {
            i += d;
            if i < 0 || i >= rows.len() as isize {
                return;
            }
            if matches!(rows[i as usize], Row::Hit { .. }) {
                self.sel = Some(i as usize);
                return;
            }
        }
    }

    fn toggle_fold(&mut self, row: Row) {
        let groups = self.outcome.groups();
        let (key, folded) = match row {
            Row::Group { g, folded } => (group_key(&groups[g]), folded),
            Row::Session { g, s, folded } => (session_key(&groups[g].sessions[s]), folded),
            _ => return,
        };
        self.shape.fold.insert(key, !folded);
    }

    fn load_more(&mut self, g: usize) {
        let key = group_key(&self.outcome.groups()[g]);
        *self.shape.more.entry(key).or_insert(0) += MORE;
    }

    fn fold_left(&mut self) {
        let rows = self.rows();
        let Some(sel) = self.selected() else { return };
        match rows[sel] {
            Row::Hit { g, s, .. } => {
                let i = rows.iter().position(
                    |r| matches!(r, Row::Session { g: g2, s: s2, .. } if *g2 == g && *s2 == s),
                );
                let key = session_key(&self.outcome.groups()[g].sessions[s]);
                self.shape.fold.insert(key, true);
                self.sel = i;
            }
            row @ Row::Session { folded: false, .. } => self.toggle_fold(row),
            Row::Session { g, .. } => {
                if let Some(i) = rows
                    .iter()
                    .position(|r| matches!(r, Row::Group { g: g2, .. } if *g2 == g))
                {
                    let key = group_key(&self.outcome.groups()[g]);
                    self.shape.fold.insert(key, true);
                    self.sel = Some(i);
                }
            }
            row @ Row::Group { folded: false, .. } => self.toggle_fold(row),
            _ => {}
        }
    }

    fn unfold_right(&mut self) {
        let rows = self.rows();
        let Some(sel) = self.selected() else { return };
        match rows[sel] {
            row @ (Row::Group { folded: true, .. } | Row::Session { folded: true, .. }) => {
                self.toggle_fold(row)
            }
            Row::More { g, .. } => self.load_more(g),
            Row::Group { .. } | Row::Session { .. } => self.sel = Some(sel + 1),
            Row::Hit { .. } => {}
        }
    }

    /// The selected hit's session messages, loaded once per session.
    pub(crate) fn context_messages(&mut self, key: &SessionKey) -> &[Message] {
        if self.context.as_ref().map(|(k, _)| k) != Some(key) {
            let messages = self.core.session_messages(key).unwrap_or_default();
            self.context = Some((key.clone(), messages));
        }
        &self.context.as_ref().expect("just loaded").1
    }

    // ---------- Start ----------

    /// Try, saved and recent suggestions, in that order.
    pub fn suggestions(&self) -> Vec<Suggestion> {
        let stored = |column, s: &StoredSearch, when| Suggestion {
            column,
            query: s.query.clone(),
            mode: MatchMode::from_name(&s.mode).unwrap_or(MatchMode::Literal),
            when,
        };
        let now = self.now();
        TRY.iter()
            .map(|(q, mode)| Suggestion {
                column: SuggestionColumn::Try,
                query: q.to_string(),
                mode: *mode,
                when: None,
            })
            .chain(
                self.config
                    .saved
                    .iter()
                    .take(5)
                    .map(|s| stored(SuggestionColumn::Saved, s, None)),
            )
            .chain(self.config.recent.iter().take(5).map(|s| {
                let when =
                    s.at.as_deref()
                        .and_then(|t| DateTime::parse_from_rfc3339(t).ok())
                        .map(|t| ago_short(now, t.with_timezone(&Utc)));
                stored(SuggestionColumn::Recent, s, when)
            }))
            .collect()
    }

    pub(crate) fn theme_mode(&self) -> ThemeMode {
        self.config.ui.theme
    }
}

/// Whether the query has anything to search for: free text or a facet (a facet-only query lists
/// the sessions it admits).
fn has_query(q: &str, mode: MatchMode) -> bool {
    aigrep_core::tokenize(q, mode).iter().any(|t| {
        matches!(
            t.kind,
            aigrep_core::TokenKind::Text | aigrep_core::TokenKind::FacetKey
        )
    })
}

/// The one-line reason shown for an invalid regex.
fn regex_error(e: &str) -> String {
    let reason = e
        .lines()
        .rev()
        .find_map(|l| l.trim().strip_prefix("error: "))
        .unwrap_or_else(|| e.lines().last().unwrap_or(e).trim());
    crate::ui::canvas::clip(&format!("invalid regex · {reason}"), 84)
}

fn toggle_facet(query: &str, key: &str, value: &str) -> String {
    split::toggle_value(query, key, value)
}

pub(crate) fn sort_name(s: Sort) -> &'static str {
    match s {
        Sort::Relevance => "relevance",
        Sort::Newest => "newest",
        Sort::Oldest => "oldest",
    }
}

pub(crate) fn grouping_name(g: Grouping) -> &'static str {
    match g {
        Grouping::Harness => "harness",
        Grouping::Project => "project",
        Grouping::Day => "day",
        Grouping::None => "none",
    }
}

/// `1 hit`, `1,284 hits`.
pub fn plural(n: usize, word: &str) -> String {
    format!("{} {word}{}", thousands(n), if n == 1 { "" } else { "s" })
}

/// A result count: `4,812`, or `≥4,812` when the search was `partial` (a lower bound).
pub fn count(n: usize, partial: bool) -> String {
    if partial {
        format!("≥{}", thousands(n))
    } else {
        thousands(n)
    }
}

/// `4,812`.
pub fn thousands(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// `2h`, `yday`, `3d` (recent searches).
pub(crate) fn ago_short(now: DateTime<Utc>, t: DateTime<Utc>) -> String {
    let mins = (now - t).num_minutes().max(0);
    match mins {
        0..=59 => format!("{mins}m"),
        60..=1439 => format!("{}h", mins / 60),
        1440..=2879 => "yday".into(),
        _ => format!("{}d", mins / 1440),
    }
}

/// `just now`, `2m ago`, `3h ago`, `5d ago` (index freshness).
pub(crate) fn ago(now: DateTime<Utc>, t: DateTime<Utc>) -> String {
    let mins = (now - t).num_minutes().max(0);
    match mins {
        0 => "just now".into(),
        1..=59 => format!("{mins}m ago"),
        60..=1439 => format!("{}h ago", mins / 60),
        _ => format!("{}d ago", mins / 1440),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggling_a_facet_adds_and_removes_its_value() {
        assert_eq!(
            toggle_facet("rate limit", "harness", "cla"),
            "rate limit harness:cla"
        );
        assert_eq!(
            toggle_facet("rate limit harness:cla role:user", "harness", "cdx"),
            "rate limit role:user harness:cla,cdx"
        );
        assert_eq!(
            toggle_facet("rate limit harness:cla", "harness", "cla"),
            "rate limit"
        );
    }

    #[test]
    fn regex_errors_keep_the_reason_line() {
        let e = "regex parse error:\n    (\n    ^\nerror: unclosed group";
        assert_eq!(regex_error(e), "invalid regex · unclosed group");
    }

    #[test]
    fn numbers_get_thousands_separators() {
        assert_eq!(thousands(4812), "4,812");
        assert_eq!(thousands(1284000), "1,284,000");
        assert_eq!(plural(1, "hit"), "1 hit");
        assert_eq!(plural(1284, "hit"), "1,284 hits");
    }
}
