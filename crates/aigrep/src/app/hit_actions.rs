//! Copy (`y` `c` `p`), export (`x`) and reveal (`R`) on a hit, from Results or the reader (the
//! prototype's `act`). Copies and the export file are [`Effect`]s; reveal re-reads the session
//! from its store through the core and lasts until the user leaves the session.

use std::ops::Range;
use std::path::{Path, PathBuf};

use aigrep_core::actions::REMOVED_WHY;
use aigrep_core::export::{self, ExportOptions};
use aigrep_core::hook::Platform;
use aigrep_core::{
    Env, HarnessId, Message, Role, SessionKey, SessionSummary, Transcript, REDACTION_MARK,
};
use chrono::Local;
use ratatui::crossterm::event::KeyCode;

use super::{App, Effect, Modal, Screen, ToastKind};

/// `(msg idx, ranges)` of a session's hits.
pub(crate) type Hits = Vec<(u32, Vec<Range<usize>>)>;

/// How a copy reaches the clipboard (decided in 05-exit-actions).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clipboard {
    /// OSC 52 only: over SSH, or on Linux with no display (devcontainers).
    Terminal,
    /// arboard, falling back to OSC 52 when it fails. On Linux OSC 52 is sent as well, since
    /// arboard's contents can vanish when aigrep exits without a clipboard manager.
    System { also_terminal: bool },
}

impl Clipboard {
    pub fn detect(env: &Env, platform: Platform) -> Clipboard {
        let ssh = env.var("SSH_CONNECTION").is_some() || env.var("SSH_TTY").is_some();
        let linux = platform == Platform::Linux;
        let display = env.var("DISPLAY").is_some() || env.var("WAYLAND_DISPLAY").is_some();
        if ssh || (linux && !display) {
            Clipboard::Terminal
        } else {
            Clipboard::System {
                also_terminal: linux,
            }
        }
    }
}

/// The session an action applies to and where in it: the reader's current hit, else the
/// selected Results hit.
#[derive(Debug, Clone)]
pub(crate) struct Target {
    pub session: SessionSummary,
    /// The hit's message `idx`.
    pub hit: Option<u32>,
    /// Every hit of the session, `(msg idx, ranges)` into the indexed text.
    pub hits: Hits,
}

/// A session shown unredacted, until the user leaves it.
#[derive(Debug, Clone)]
pub(crate) struct Revealed {
    pub key: SessionKey,
    /// The screen it was revealed on; leaving it hides the secrets again.
    pub screen: Screen,
    pub transcript: Transcript,
    /// The reader's indexed transcript and hits, restored when redaction returns.
    pub reader: Option<(Transcript, Hits)>,
}

/// What the reveal modal shows.
#[derive(Debug, Clone)]
pub struct RevealPreview {
    pub harness: HarnessId,
    pub project: String,
    /// Redaction marks in the session.
    pub values: usize,
    /// Messages cut at the index's cap.
    pub truncated: usize,
    /// `msg <n> · <HH:MM>` of the first message holding a mark.
    pub at: String,
    /// The redacted token, split into `VAR=` and the value.
    pub token: Option<(String, String)>,
}

/// The export modal's state; the options persist between exports.
#[derive(Debug, Clone, Default)]
pub struct ExportState {
    pub sel: usize,
    pub opts: ExportOptions,
    pub(crate) target: Option<Target>,
    /// The session's indexed (redacted) messages.
    pub(crate) messages: Vec<Message>,
    /// The first heading and line of the export.
    pub preview: (String, String),
}

/// The export modal's rows: label and option.
pub const EXPORT_ROWS: usize = 5;

#[derive(Debug, Default)]
pub(crate) struct ActionState {
    pub export: ExportState,
    pub reveal: Option<RevealPreview>,
    pub revealed: Option<Revealed>,
}

impl ExportState {
    pub fn get(&self, i: usize) -> bool {
        let o = &self.opts;
        [
            o.tools,
            o.shell_output,
            o.redact,
            o.bold_hits,
            o.front_matter,
        ][i]
    }

    fn toggle(&mut self, i: usize) {
        let o = &mut self.opts;
        let v = match i {
            0 => &mut o.tools,
            1 => &mut o.shell_output,
            2 => &mut o.redact,
            3 => &mut o.bold_hits,
            _ => &mut o.front_matter,
        };
        *v = !*v;
    }

    fn refresh_preview(&mut self) {
        let Some(t) = &self.target else { return };
        let opts = ExportOptions {
            redact: true,
            ..self.opts
        };
        let md = export::markdown(&t.session, &self.messages, &t.hits, &opts);
        let mut lines = md.lines().skip_while(|l| !l.starts_with("## "));
        let head = lines.next().unwrap_or("").to_string();
        let body = lines
            .find(|l| !l.trim().is_empty())
            .unwrap_or("")
            .to_string();
        self.preview = (head, body);
    }

    pub fn session(&self) -> Option<&SessionSummary> {
        self.target.as_ref().map(|t| &t.session)
    }

    pub fn message_count(&self) -> usize {
        self.messages.len()
    }

    pub fn hit_count(&self) -> usize {
        self.target.as_ref().map_or(0, |t| t.hits.len())
    }
}

impl App {
    /// The session an action applies to (the prototype's `cur`).
    pub(crate) fn hit_target(&self) -> Option<Target> {
        if self.screen == Screen::Reader {
            let r = self.reader.as_ref()?;
            return Some(Target {
                session: r.session.clone(),
                hit: r.current(),
                hits: self
                    .acts
                    .revealed
                    .as_ref()
                    .and_then(|rv| rv.reader.as_ref())
                    .map_or_else(|| r.hits.clone(), |(_, hits)| hits.clone()),
            });
        }
        let pos = self.current()?;
        let (sr, h) = (self.session_at(pos), pos.hit);
        Some(Target {
            session: sr.session.clone(),
            hit: sr.hits.get(h).map(|h| h.hit.msg_idx),
            hits: sr
                .hits
                .iter()
                .map(|h| (h.hit.msg_idx, h.hit.ranges.clone()))
                .collect(),
        })
    }

    /// The target's messages as shown: revealed when it is, else as indexed.
    fn shown_messages(&self, t: &Target) -> Vec<Message> {
        if let Some(rv) = self
            .acts
            .revealed
            .as_ref()
            .filter(|rv| rv.key == t.session.key)
        {
            return rv.transcript.messages.clone();
        }
        if let Some(r) = self
            .reader
            .as_ref()
            .filter(|r| r.session.key == t.session.key)
        {
            return r.transcript.messages.clone();
        }
        self.core
            .transcript(&t.session.key)
            .unwrap_or_default()
            .messages
    }

    /// Whether the session on screen is shown unredacted.
    pub fn revealed(&self) -> bool {
        self.acts.revealed.is_some()
    }

    pub fn export_state(&self) -> &ExportState {
        &self.acts.export
    }

    pub fn reveal_preview(&self) -> Option<&RevealPreview> {
        self.acts.reveal.as_ref()
    }

    /// Queues a copy and toasts `copied <what>`; OSC 52-only copies say so.
    fn copied(&mut self, text: String, what: &str, kind: ToastKind) {
        self.exit.effects.push(Effect::Copy(text));
        let toast = match self.opts.clipboard {
            Clipboard::Terminal => format!("copied · via terminal · {what}"),
            Clipboard::System { .. } => format!("copied {what}"),
        };
        self.show_toast(&toast, kind);
    }

    /// `y`: the project path.
    pub(crate) fn copy_path(&mut self) {
        let Some(t) = self.hit_target() else { return };
        let Some(dir) = t.session.project.clone() else {
            return self.show_toast(
                "no project recorded · cd, editor and pane are off",
                ToastKind::Warn,
            );
        };
        let mut what = self.display_path(&dir);
        if !self.project_exists(&dir) {
            what.push_str(" (folder deleted)");
        }
        self.copied(dir.display().to_string(), &what, ToastKind::Good);
    }

    /// `c`: the nearest code block or diff at or after the hit (within four messages).
    pub(crate) fn copy_code(&mut self) {
        let Some(t) = self.hit_target() else { return };
        let messages = self.shown_messages(&t);
        let from = position(&messages, t.hit);
        let found = messages
            .iter()
            .skip(from)
            .take(4)
            .find(|m| matches!(m.role, Role::Code | Role::Diff));
        let Some(m) = found else {
            return self.show_toast("no code block near this hit", ToastKind::Warn);
        };
        let n = m.text.lines().count();
        let kind = match m.role {
            Role::Diff => "diff".to_string(),
            _ => m.lang.clone().unwrap_or_else(|| "text".into()),
        };
        let mut what = format!("{} · {kind}", crate::ui::text::plural(n, "line"));
        if let Some(name) = m.files.first().and_then(|f| f.file_name()) {
            what.push_str(&format!(" from {}", name.to_string_lossy()));
        }
        let text = m.text.clone();
        self.copied(text, &what, ToastKind::Good);
    }

    /// `p`: the nearest user prompt at or before the hit.
    pub(crate) fn copy_prompt(&mut self) {
        let Some(t) = self.hit_target() else { return };
        let messages = self.shown_messages(&t);
        let to = position(&messages, t.hit);
        let found = messages
            .iter()
            .take(to + 1)
            .rev()
            .find(|m| m.role == Role::User);
        let Some(m) = found else {
            return self.show_toast("no prompt before this hit", ToastKind::Warn);
        };
        let line = m.text.split_whitespace().collect::<Vec<_>>().join(" ");
        let what = format!("prompt · “{}”", crate::ui::canvas::clip(&line, 52));
        let text = m.text.clone();
        self.copied(text, &what, ToastKind::Good);
    }

    // ---------- export ----------

    /// `x`: the export modal, on the target session.
    pub(crate) fn open_export(&mut self) {
        let Some(t) = self.hit_target() else { return };
        let messages = self
            .core
            .transcript(&t.session.key)
            .unwrap_or_default()
            .messages;
        let ex = &mut self.acts.export;
        ex.sel = 0;
        ex.target = Some(t);
        ex.messages = messages;
        ex.refresh_preview();
        self.modals.push(Modal::Export);
    }

    /// The file the export writes: `~/Downloads/<date> <project> <harness> <id>.md`, or the
    /// first of `… (2).md`, `… (3).md`… that doesn't exist: an export never overwrites.
    pub fn export_path(&self) -> Option<PathBuf> {
        let s = self.acts.export.session()?;
        Some(free_path(
            &self.opts.home.join("Downloads").join(export::file_name(s)),
        ))
    }

    /// The bold-hits option's label: the query's free text.
    pub fn export_query(&self) -> String {
        aigrep_core::tokenize(&self.query, self.mode)
            .iter()
            .filter(|t| matches!(t.kind, aigrep_core::TokenKind::Text))
            .filter_map(|t| self.query.get(t.span.clone()))
            .map(|t| t.trim_matches('"').to_string())
            .collect::<Vec<_>>()
            .join(" ")
    }

    pub(crate) fn select_export_row(&mut self, i: usize) {
        let ex = &mut self.acts.export;
        ex.sel = i.min(EXPORT_ROWS - 1);
        ex.toggle(ex.sel);
        ex.refresh_preview();
    }

    pub(crate) fn export_key(&mut self, code: KeyCode) {
        let ex = &mut self.acts.export;
        match code {
            KeyCode::Down | KeyCode::Char('j') => ex.sel = (ex.sel + 1).min(EXPORT_ROWS - 1),
            KeyCode::Up | KeyCode::Char('k') => ex.sel = ex.sel.saturating_sub(1),
            KeyCode::Char(' ') => {
                ex.toggle(ex.sel);
                ex.refresh_preview();
            }
            KeyCode::Enter => self.export(),
            _ => {}
        }
    }

    /// `enter` in the export modal: render the Markdown and queue the file write. Without
    /// redaction the session is re-read from its store.
    fn export(&mut self) {
        self.modals.pop();
        let Some(path) = self.export_path() else {
            return;
        };
        let ex = &self.acts.export;
        let Some(t) = ex.target.clone() else { return };
        let opts = ex.opts;
        let (messages, hits) = if opts.redact {
            (ex.messages.clone(), t.hits.clone())
        } else {
            match self.core.reveal(&t.session) {
                Ok(Some(full)) => {
                    let hits = remap_hits(&ex.messages, &t.hits, &full.messages);
                    (full.messages, hits)
                }
                _ => return self.show_toast("source gone · can't reveal", ToastKind::Warn),
            }
        };
        let text = export::markdown(&t.session, &messages, &hits, &opts);
        let toast = format!(
            "wrote {} · {}{}",
            self.display_path(&path),
            crate::ui::text::plural(messages.len(), "message"),
            if opts.redact { " · redacted" } else { "" }
        );
        self.exit.effects.push(Effect::Export { path, text });
        self.show_toast(&toast, ToastKind::Good);
    }

    // ---------- reveal ----------

    /// `R`: hide the revealed session again, or open the reveal modal when the session holds a
    /// redacted value or a truncated message.
    pub(crate) fn toggle_reveal(&mut self) {
        let Some(t) = self.hit_target() else { return };
        if self.acts.revealed.is_some() {
            self.hide_revealed();
            return self.show_toast("redaction back on", ToastKind::Good);
        }
        if !self.config.privacy.allow_reveal {
            return self.show_toast("reveal is off in Settings", ToastKind::Info);
        }
        // A removed session stays redacted even then: say why below.
        if !self.config.privacy.redact && !t.session.removed {
            return self.show_toast("redaction is off in Settings", ToastKind::Info);
        }
        let indexed = self.core.transcript(&t.session.key).unwrap_or_default();
        let values: usize = indexed
            .messages
            .iter()
            .map(|m| m.text.matches(REDACTION_MARK).count())
            .sum();
        if values == 0 && indexed.truncated.is_empty() {
            return self.show_toast("nothing redacted in this session", ToastKind::Info);
        }
        if t.session.removed {
            let (what, state) = match values {
                0 => ("the full text", "truncated"),
                _ => ("this secret", "redacted"),
            };
            let text =
                format!("can't reveal {what} · {REMOVED_WHY}, and the index only has it {state}");
            return self.show_toast(&text, ToastKind::Warn);
        }
        let (pos, m) = indexed
            .messages
            .iter()
            .enumerate()
            .find(|(_, m)| m.text.contains(REDACTION_MARK))
            .or_else(|| {
                indexed
                    .messages
                    .iter()
                    .enumerate()
                    .find(|(_, m)| indexed.is_truncated(m.idx))
            })
            .expect("a redacted or truncated message");
        let time =
            m.ts.map(|t| format!(" · {}", t.with_timezone(&Local).format("%H:%M")))
                .unwrap_or_default();
        self.acts.reveal = Some(RevealPreview {
            harness: t.session.key.harness,
            project: t
                .session
                .project
                .as_deref()
                .map_or_else(|| "(no project)".into(), |p| self.display_path(p)),
            values,
            truncated: indexed.truncated.len(),
            at: format!("msg {}{time}", pos + 1),
            token: token(&m.text),
        });
        self.modals.push(Modal::Reveal);
    }

    /// `enter` in the reveal modal: re-read the session from its store. Opened from Settings,
    /// it turns redaction off.
    pub(crate) fn reveal_confirm(&mut self) {
        self.modals.pop();
        if self.screen == Screen::Settings {
            self.config.privacy.redact = false;
            self.reload_reader();
            if self.save_config() {
                self.show_toast("redaction off · the Reader shows secrets", ToastKind::Warn);
            }
            return;
        }
        let Some(t) = self.hit_target() else { return };
        let transcript = match self.core.reveal(&t.session) {
            Ok(Some(full)) => full,
            _ => return self.show_toast("source gone · can't reveal", ToastKind::Warn),
        };
        let mut reader = None;
        if let Some(r) = self
            .reader
            .as_mut()
            .filter(|r| self.screen == Screen::Reader && r.session.key == t.session.key)
        {
            let hits = remap_hits(&r.transcript.messages, &r.hits, &transcript.messages);
            let old_hits = std::mem::replace(&mut r.hits, hits);
            let old = r.transcript.clone();
            r.show_revealed(transcript.clone());
            reader = Some((old, old_hits));
        }
        self.acts.revealed = Some(Revealed {
            key: t.session.key,
            screen: self.screen,
            transcript,
            reader,
        });
        self.show_toast("secret visible · R hides it again", ToastKind::Warn);
    }

    /// Split's live transcript shows the revealed text while its session is revealed.
    pub(crate) fn reveal_live(&self, live: &mut super::Reader) {
        let Some(rv) = self.acts.revealed.as_ref() else {
            return;
        };
        if rv.key != live.session.key || live.transcript == rv.transcript {
            return;
        }
        live.hits = remap_hits(
            &live.transcript.messages,
            &live.hits,
            &rv.transcript.messages,
        );
        live.show_revealed(rv.transcript.clone());
    }

    /// Redaction returns: the reader gets its indexed transcript back, and Split's live
    /// transcript is reloaded.
    fn hide_revealed(&mut self) {
        let Some(rv) = self.acts.revealed.take() else {
            return;
        };
        self.split.live = None;
        if let (Some(r), Some((transcript, hits))) = (self.reader.as_mut(), rv.reader) {
            if r.session.key == rv.key {
                r.transcript = transcript;
                r.hits = hits;
                r.secrets.clear();
            }
        }
    }

    /// With redaction off (Settings), a reader shows its session as the store has it.
    pub(crate) fn unredact(&self, r: &mut super::Reader) {
        if !self.shows_secrets() {
            return;
        }
        if let Ok(Some(full)) = self.core.reveal(&r.session) {
            r.hits = remap_hits(&r.transcript.messages, &r.hits, &full.messages);
            r.show_revealed(full);
        }
    }

    /// The redact setting changed: the open reader (and Split's live transcript) follow it.
    pub(crate) fn reload_reader(&mut self) {
        self.split.live = None;
        let Some(mut r) = self.reader.take() else {
            return;
        };
        if !self.shows_secrets() {
            let indexed = self.core.transcript(&r.session.key).unwrap_or_default();
            r.hits = remap_hits(&r.transcript.messages, &r.hits, &indexed.messages);
            r.transcript = indexed;
            r.secrets.clear();
        } else {
            self.unredact(&mut r);
        }
        self.reader = Some(r);
    }

    /// After every event: leaving the revealed session (another session, another screen)
    /// brings redaction back.
    pub(crate) fn sync_reveal(&mut self) {
        let Some(rv) = &self.acts.revealed else {
            return;
        };
        let here = match self.screen {
            Screen::Reader => self.reader.as_ref().map(|r| r.session.key.clone()),
            _ => self.hit_target().map(|t| t.session.key),
        };
        if self.screen != rv.screen || here.as_ref() != Some(&rv.key) {
            self.hide_revealed();
        }
    }
}

/// The position of the message with `idx` (0 when unknown).
fn position(messages: &[Message], idx: Option<u32>) -> usize {
    idx.and_then(|idx| messages.iter().position(|m| m.idx == idx))
        .unwrap_or(0)
}

/// Hit ranges into `old` messages, found again in `new` ones.
fn remap_hits(old: &[Message], hits: &[(u32, Vec<Range<usize>>)], new: &[Message]) -> Hits {
    hits.iter()
        .map(|(idx, ranges)| {
            let text = |ms: &[Message]| ms.iter().find(|m| m.idx == *idx).map(|m| m.text.clone());
            let ranges = match (text(old), text(new)) {
                (Some(o), Some(n)) if o != n => export::remap_ranges(&o, ranges, &n),
                _ => ranges.clone(),
            };
            (*idx, ranges)
        })
        .collect()
}

/// The whitespace-delimited token holding the first redaction mark, split after its last `=`
/// (`DB_PASSWORD=` + `xxx…████████`).
fn token(text: &str) -> Option<(String, String)> {
    let word = text
        .split_whitespace()
        .find(|w| w.contains(REDACTION_MARK))?;
    let word = word.trim_end_matches([',', '.', ';', ')', '"', '\'']);
    let mark = word.find(REDACTION_MARK)?;
    match word[..mark].rfind('=') {
        Some(eq) => Some((word[..=eq].to_string(), word[eq + 1..].to_string())),
        None => Some((String::new(), word.to_string())),
    }
}

/// `path`, or the first `<stem> (n).<ext>` (n = 2, 3, …) that doesn't exist.
fn free_path(path: &Path) -> PathBuf {
    if !path.exists() {
        return path.to_path_buf();
    }
    let stem = path
        .file_stem()
        .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
    let ext = path
        .extension()
        .map_or_else(String::new, |e| format!(".{}", e.to_string_lossy()));
    (2..)
        .map(|n| path.with_file_name(format!("{stem} ({n}){ext}")))
        .find(|p| !p.exists())
        .expect("a free name")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(vars: &[(&str, &str)]) -> Env {
        Env::new(
            "/home/u".into(),
            "/home/u/.local/share".into(),
            vars.iter().map(|(k, v)| (k.to_string(), v.to_string())),
        )
    }

    #[test]
    fn the_clipboard_route_follows_the_decision() {
        use Clipboard::*;
        let mac = Platform::MacOs;
        let linux = Platform::Linux;
        let win = Platform::Windows;
        let display = [("DISPLAY", ":0")];
        let wayland = [("WAYLAND_DISPLAY", "wayland-0")];
        assert_eq!(
            Clipboard::detect(&env(&[]), mac),
            System {
                also_terminal: false
            }
        );
        assert_eq!(
            Clipboard::detect(&env(&[]), win),
            System {
                also_terminal: false
            }
        );
        assert_eq!(
            Clipboard::detect(&env(&[]), linux),
            Terminal,
            "devcontainer"
        );
        assert_eq!(
            Clipboard::detect(&env(&display), linux),
            System {
                also_terminal: true
            }
        );
        assert_eq!(
            Clipboard::detect(&env(&wayland), linux),
            System {
                also_terminal: true
            }
        );
        let ssh = [
            ("SSH_CONNECTION", "1.2.3.4 5 6.7.8.9 22"),
            ("DISPLAY", ":0"),
        ];
        assert_eq!(Clipboard::detect(&env(&ssh), linux), Terminal);
        assert_eq!(
            Clipboard::detect(&env(&[("SSH_TTY", "/dev/pts/1")]), mac),
            Terminal
        );
    }

    #[test]
    fn the_reveal_token_splits_after_the_variable() {
        let t = token("and DB_PASSWORD=xxx…████████ is in .env").unwrap();
        assert_eq!(t, ("DB_PASSWORD=".into(), "xxx…████████".into()));
        let t = token("The planted token ghp_…████████, stopped").unwrap();
        assert_eq!(t, (String::new(), "ghp_…████████".into()));
        assert_eq!(token("nothing here"), None);
    }
}
