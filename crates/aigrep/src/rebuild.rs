//! Asking before a rebuild of the index drops removed sessions (ADR 0007), for every headless
//! command: on a terminal the user exports them first, rebuilds or quits; `--yes` rebuilds;
//! without a terminal the command refuses.

use std::io::{self, BufRead, IsTerminal, Write};
use std::path::PathBuf;

use aigrep_core::{Aigrep, AtStake, DroppedSessions, Env, Error, RescanSummary};

use crate::{download, env, headless, Failure};

/// The export folder aigrep suggests, here and in the launch modal.
pub(crate) const EXPORT_DIR: &str = "~/Downloads/aigrep-removed";

/// Whether the command line already agrees to a rebuild that drops removed sessions.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Consent {
    Given,
    /// Not yet: ask, or refuse and name the flags that agree.
    Missing(&'static str),
}

impl Consent {
    /// For a command whose `--yes` covers the rebuild.
    pub(crate) fn from_yes(yes: bool) -> Self {
        if yes {
            Consent::Given
        } else {
            Consent::Missing("--yes")
        }
    }

    /// For `index --semantic`, whose `--yes` is about the download: it covers the rebuild only
    /// with `--rebuild`.
    pub(crate) fn for_semantic(rebuild: bool, yes: bool) -> Self {
        if rebuild {
            Self::from_yes(yes)
        } else {
            Consent::Missing("--rebuild --yes")
        }
    }
}

/// Opens the index, asking first when its format changed and the rebuild would drop sessions for
/// good.
pub(crate) fn open(consent: Consent) -> Result<Aigrep, Failure> {
    let mut opened = Aigrep::open(env());
    while let Err(Error::WouldDropRemoved(at_stake)) = opened {
        settle(&at_stake, consent)?;
        // Refused again, and asked again, when more is at stake by now.
        opened = Aigrep::open_dropping(env(), &at_stake);
    }
    Ok(opened?)
}

/// Asks before `index --rebuild` drops sessions for good. `Ok` means go on, with what the user
/// agreed to lose.
pub(crate) fn confirm(core: &Aigrep, consent: Consent) -> Result<Option<AtStake>, Failure> {
    match core.check_rebuild() {
        Err(Error::WouldDropRemoved(at_stake)) => {
            settle(&at_stake, consent)?;
            Ok(Some(at_stake))
        }
        checked => {
            checked?;
            Ok(None)
        }
    }
}

/// Rebuilds the index, asking first when that would drop more for good than the user `agreed` to.
pub(crate) fn rebuild(
    core: &mut Aigrep,
    agreed: Option<AtStake>,
    consent: Consent,
) -> Result<RescanSummary, Failure> {
    let mut rebuilt = match agreed {
        Some(agreed) => core.rebuild_dropping(&agreed, &mut |_| {}),
        None => core.rebuild(&mut |_| {}),
    };
    while let Err(Error::WouldDropRemoved(at_stake)) = rebuilt {
        settle(&at_stake, consent)?;
        rebuilt = core.rebuild_dropping(&at_stake, &mut |_| {});
    }
    Ok(rebuilt?)
}

/// `Ok` once the user agrees to the rebuild, the sessions it drops exported if they chose so.
fn settle(at_stake: &AtStake, consent: Consent) -> Result<(), Failure> {
    let mut err = io::stderr().lock();
    let Consent::Missing(flags) = consent else {
        let what = match at_stake {
            AtStake::Sessions(dropped) => format!("dropping {}", counted(dropped)),
            AtStake::Unreadable(why) => format!("it can't be read ({why})"),
        };
        writeln!(err, "aigrep: rebuilding the index · {what}")?;
        return Ok(());
    };
    if !io::stdin().is_terminal() {
        return Err(Failure::InvalidQuery(format!(
            "{at_stake}: run `aigrep index --rebuild` in a terminal to choose what to do, or add \
             {flags} to rebuild it anyway"
        )));
    }
    writeln!(err, "{at_stake}")?;
    let mut input = io::stdin().lock();
    let go_on = match at_stake {
        AtStake::Sessions(dropped) => ask(&env(), dropped, &mut input, &mut err)?,
        AtStake::Unreadable(_) => download::ask("Rebuild it?", &mut input, &mut err)?,
    };
    if go_on {
        Ok(())
    } else {
        Err(Failure::Other("nothing rebuilt".into()))
    }
}

/// `2 removed sessions`
fn counted(dropped: &DroppedSessions) -> String {
    headless::count(dropped.count(), dropped.noun())
}

/// Export first, rebuild or quit: whether to go on with the rebuild. Anything but the first two
/// is a quit.
fn ask(
    env: &Env,
    dropped: &DroppedSessions,
    input: &mut dyn BufRead,
    output: &mut dyn Write,
) -> Result<bool, Failure> {
    let them = if dropped.count() == 1 { "it" } else { "them" };
    write!(
        output,
        "[e]xport {them} as Markdown, then rebuild · [r]ebuild now · [q]uit: "
    )?;
    output.flush()?;
    let answer = read_line(input)?.unwrap_or_default().to_ascii_lowercase();
    match answer.as_str() {
        "r" | "rebuild" => return Ok(true),
        "e" | "export" => {}
        _ => return Ok(false),
    }
    write!(output, "Export to which folder? [{EXPORT_DIR}] ")?;
    output.flush()?;
    let Some(folder) = read_line(input)? else {
        return Ok(false);
    };
    let folder = match folder.as_str() {
        "" => typed_folder(env, EXPORT_DIR),
        typed => typed_folder(env, typed),
    };
    let files = Aigrep::export_dropped(env, dropped, &folder, &mut |_| {})
        .map_err(|e| format!("nothing rebuilt: the export failed: {e}"))?;
    let sessions = headless::count(files.len(), dropped.noun());
    writeln!(output, "exported {sessions} to {}", folder.display())?;
    Ok(true)
}

/// The folder a user typed: `~` is the home, and a relative path is under the current directory.
pub(crate) fn typed_folder(env: &Env, typed: &str) -> PathBuf {
    if typed == "~" || typed.starts_with("~/") || typed.starts_with("~\\") {
        env.expand(typed)
    } else {
        env.cwd().join(typed)
    }
}

/// One answer, trimmed; `None` at the end of the input.
fn read_line(input: &mut dyn BufRead) -> io::Result<Option<String>> {
    let mut line = String::new();
    Ok((input.read_line(&mut line)? > 0).then(|| line.trim().to_string()))
}
