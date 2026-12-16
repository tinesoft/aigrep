//! The thin executor: performs the [`Effect`]s the App returns. Smoke-tested only; the App's
//! tests assert on the effects themselves.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::process::{Command, Stdio};

use aigrep_core::hook::{self, Platform};
use aigrep_core::{actions, Env};

use crate::app::{Clipboard, Effect};

/// Performs one effect. `out` is the terminal, for OSC 52.
pub fn perform(effect: &Effect, out: &mut impl Write) -> io::Result<()> {
    match effect {
        Effect::Copy(text) => {
            let route = Clipboard::detect(&Env::from_process(), Platform::current());
            copy(route, text, out, &mut SystemClipboard)
        }
        Effect::AppendHook { rc, text } => append_hook(rc, text),
        Effect::Cd { file, dir } => write_cd(file, dir),
        Effect::Resume { dir, argv } => resume(dir, argv),
        Effect::OpenPane(argv) => open_pane(argv),
        Effect::OpenEditor { argv, gui: true } => spawn_detached(argv),
        // The caller suspends the TUI around this (see `tui::event_loop`).
        Effect::OpenEditor { argv, gui: false } => command(argv).status().map(|_| ()),
        Effect::Export { path, text } => write_export(path, text),
        // stdout itself, not the terminal: `cd "$(aigrep)"` reads it.
        Effect::Print(dir) => writeln!(io::stdout(), "{}", dir.display()),
    }
}

/// A command for `argv`, its program looked up on `PATH` (so npm's `.cmd` shims run on
/// Windows), with no shell in between.
fn command(argv: &[String]) -> Command {
    let path = std::env::var("PATH").unwrap_or_default();
    let program = actions::find_on_path(&argv[0], &path).unwrap_or_else(|| argv[0].clone().into());
    let mut cmd = Command::new(program);
    cmd.args(&argv[1..]);
    cmd
}

/// Hands the terminal to the harness in `dir`: `exec` on Unix (returns only on failure).
#[cfg(unix)]
fn resume(dir: &Path, argv: &[String]) -> io::Result<()> {
    use std::os::unix::process::CommandExt;
    Err(command(argv).current_dir(dir).exec())
}

/// Windows has no `exec`: spawn, wait with Ctrl-C ignored by aigrep, and exit with the child's code.
#[cfg(windows)]
fn resume(dir: &Path, argv: &[String]) -> io::Result<()> {
    std::env::set_current_dir(dir)?;
    let _ = ctrlc::set_handler(|| {});
    let status = command(argv).current_dir(dir).status()?;
    std::process::exit(status.code().unwrap_or(1))
}

/// Asks tmux, zellij, Windows Terminal or WezTerm for a pane; aigrep keeps running.
fn open_pane(argv: &[String]) -> io::Result<()> {
    let out = command(argv).stdin(Stdio::null()).output()?;
    if out.status.success() {
        return Ok(());
    }
    let err = String::from_utf8_lossy(&out.stderr);
    let msg = err.lines().next().unwrap_or("failed").trim().to_string();
    Err(io::Error::other(msg))
}

/// A GUI editor: started with no terminal I/O and not waited for (a thread reaps it).
fn spawn_detached(argv: &[String]) -> io::Result<()> {
    let mut child = command(argv)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// The system clipboard, behind a trait so the routing is testable.
trait System {
    fn set(&mut self, text: &str) -> Result<(), String>;
}

/// arboard. The handle is kept for the whole run: on X11 the copied text lives only as long as
/// its owner.
struct SystemClipboard;

impl System for SystemClipboard {
    fn set(&mut self, text: &str) -> Result<(), String> {
        use std::sync::{Mutex, OnceLock};
        static HANDLE: OnceLock<Mutex<Option<arboard::Clipboard>>> = OnceLock::new();
        let mut handle = HANDLE
            .get_or_init(|| Mutex::new(None))
            .lock()
            .map_err(|e| e.to_string())?;
        if handle.is_none() {
            *handle = Some(arboard::Clipboard::new().map_err(|e| e.to_string())?);
        }
        let cb = handle.as_mut().expect("just set");
        cb.set_text(text).map_err(|e| e.to_string())
    }
}

/// Copies along `route`: OSC 52 only, or arboard (falling back to OSC 52, and also sending it
/// on Linux).
fn copy(
    route: Clipboard,
    text: &str,
    out: &mut impl Write,
    system: &mut impl System,
) -> io::Result<()> {
    let osc52 = match route {
        Clipboard::Terminal => true,
        Clipboard::System { also_terminal } => system.set(text).is_err() || also_terminal,
    };
    if osc52 {
        write!(out, "\x1b]52;c;{}\x07", base64(text.as_bytes()))?;
        out.flush()?;
    }
    Ok(())
}

/// Writes an exported session, creating its folder (`~/Downloads`) when missing. Never
/// overwrites: the App picked a free name, and a file that appeared since is an error.
fn write_export(path: &Path, text: &str) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?
        .write_all(text.as_bytes())
}

/// Appends `text` to `rc` unless it already holds a hook; creates the file (and its folder)
/// when missing. Never rewrites what is there.
fn append_hook(rc: &Path, text: &str) -> io::Result<()> {
    let existing = match fs::read_to_string(rc) {
        Ok(s) => Some(s),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let Some(add) = hook::append_text(existing.as_deref(), text) else {
        return Ok(());
    };
    if let Some(dir) = rc.parent() {
        fs::create_dir_all(dir)?;
    }
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(rc)?
        .write_all(add.as_bytes())
}

/// Writes the folder to the wrapper's temp file. aigrep never creates or deletes that file.
fn write_cd(file: &Path, dir: &Path) -> io::Result<()> {
    let mut f = OpenOptions::new().write(true).truncate(true).open(file)?;
    f.write_all(dir.to_string_lossy().as_bytes())
}

fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        for i in 0..4 {
            if i <= chunk.len() {
                s.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn smoke() {
        let dir = tempfile::TempDir::new().unwrap();
        let mut term = vec![];
        assert_eq!(base64(b"ab"), "YWI=");

        let rc = dir.path().join("cfg/fish/config.fish");
        let append = Effect::AppendHook {
            rc: rc.clone(),
            text: hook::Shell::Fish.rc_block(true),
        };
        perform(&append, &mut term).unwrap();
        perform(&append, &mut term).unwrap();
        let block = "# >>> aigrep >>>\naigrep init fish | source\n# <<< aigrep <<<\n";
        assert_eq!(fs::read_to_string(&rc).unwrap(), block);

        let file = dir.path().join("cd");
        let cd = Effect::Cd {
            file: file.clone(),
            dir: PathBuf::from("/tmp/my project"),
        };
        assert!(perform(&cd, &mut term).is_err(), "never creates the file");
        fs::write(&file, "old path that is longer").unwrap();
        perform(&cd, &mut term).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "/tmp/my project");

        let pane = Effect::OpenPane(vec!["false".into()]);
        assert!(
            perform(&pane, &mut term).is_err(),
            "a failing pane command is reported"
        );
        let missing = Effect::OpenEditor {
            argv: vec!["aigrep-no-such-editor".into(), "/tmp".into()],
            gui: true,
        };
        assert!(perform(&missing, &mut term).is_err());

        let path = dir.path().join("Downloads/2026-11-02 demo cla 11111111.md");
        let export = Effect::Export {
            path: path.clone(),
            text: "# demo\n".into(),
        };
        perform(&export, &mut term).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "# demo\n");
        fs::write(&path, "mine").unwrap();
        assert!(perform(&export, &mut term).is_err(), "never overwrites");
        assert_eq!(fs::read_to_string(&path).unwrap(), "mine");
    }

    /// Records what reached the system clipboard; fails when `broken`.
    #[derive(Default)]
    struct Fake {
        got: Vec<String>,
        broken: bool,
    }

    impl System for Fake {
        fn set(&mut self, text: &str) -> Result<(), String> {
            if self.broken {
                return Err("no clipboard".into());
            }
            self.got.push(text.into());
            Ok(())
        }
    }

    #[test]
    fn copies_follow_the_route_and_fall_back_to_osc52() {
        const OSC: &[u8] = b"\x1b]52;c;L3RtcC9kZW1v\x07";
        let run = |route, broken| {
            let (mut term, mut sys) = (
                vec![],
                Fake {
                    broken,
                    ..Fake::default()
                },
            );
            copy(route, "/tmp/demo", &mut term, &mut sys).unwrap();
            (term, sys.got)
        };
        let demo = vec!["/tmp/demo".to_string()];
        assert_eq!(run(Clipboard::Terminal, false), (OSC.to_vec(), vec![]));
        let mac = Clipboard::System {
            also_terminal: false,
        };
        assert_eq!(run(mac, false), (vec![], demo.clone()));
        assert_eq!(run(mac, true), (OSC.to_vec(), vec![]), "fallback");
        let linux = Clipboard::System {
            also_terminal: true,
        };
        assert_eq!(run(linux, false), (OSC.to_vec(), demo));
    }
}
