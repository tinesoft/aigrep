//! Asking before a rebuild of the index drops removed sessions (ADR 0007), for every headless
//! command: on a terminal the user exports them first, rebuilds or quits; `--yes` rebuilds;
//! without a terminal the command refuses.

use std::io::{self, BufRead, IsTerminal, Write};
use std::path::PathBuf;

use aigrep_core::{Aigrep, AtStake, Env, Error};

use crate::{download, env, headless, Failure};

/// Opens the index, asking first when its format changed and the rebuild would drop removed
/// sessions.
pub(crate) fn open(yes: bool) -> Result<Aigrep, Failure> {
    match Aigrep::open(env()) {
        Err(Error::WouldDropRemoved(at_stake)) => {
            settle(&at_stake, yes)?;
            Ok(Aigrep::open_dropping_removed(env())?)
        }
        opened => Ok(opened?),
    }
}

/// Asks before `index --rebuild` drops removed sessions. `Ok` means go on.
pub(crate) fn confirm(core: &mut Aigrep, yes: bool) -> Result<(), Failure> {
    match core.check_rebuild() {
        Err(Error::WouldDropRemoved(at_stake)) => settle(&at_stake, yes),
        checked => Ok(checked?),
    }
}

/// `Ok` once the user agrees to the rebuild, their removed sessions exported if they chose so.
fn settle(at_stake: &AtStake, yes: bool) -> Result<(), Failure> {
    let mut err = io::stderr().lock();
    if yes {
        let what = match at_stake {
            AtStake::Removed(n) => format!("dropping {}", headless::count(*n, "removed session")),
            AtStake::Unreadable(why) => format!("it can't be read ({why})"),
        };
        writeln!(err, "aigrep: rebuilding the index · {what}")?;
        return Ok(());
    }
    if !io::stdin().is_terminal() {
        return Err(Failure::InvalidQuery(format!(
            "{at_stake}: run `aigrep index --rebuild` in a terminal to choose what to do, or add \
             --yes to rebuild it anyway"
        )));
    }
    writeln!(err, "{at_stake}")?;
    let mut input = io::stdin().lock();
    let go_on = match at_stake {
        AtStake::Removed(_) => ask(&env(), &mut input, &mut err)?,
        AtStake::Unreadable(_) => download::ask("Rebuild it?", &mut input, &mut err)?,
    };
    if go_on {
        Ok(())
    } else {
        Err(Failure::Other("nothing rebuilt".into()))
    }
}

/// Export first, rebuild or quit: whether to go on with the rebuild. Anything but the first two
/// is a quit.
fn ask(env: &Env, input: &mut dyn BufRead, output: &mut dyn Write) -> Result<bool, Failure> {
    write!(
        output,
        "[e]xport them as Markdown, then rebuild · [r]ebuild now · [q]uit: "
    )?;
    output.flush()?;
    let answer = read_line(input)?.unwrap_or_default().to_ascii_lowercase();
    match answer.as_str() {
        "r" | "rebuild" => return Ok(true),
        "e" | "export" => {}
        _ => return Ok(false),
    }
    let default = env.home().join("Downloads").join("aigrep removed sessions");
    write!(output, "Export to which folder? [{}] ", default.display())?;
    output.flush()?;
    let Some(folder) = read_line(input)? else {
        return Ok(false);
    };
    let folder = match folder.as_str() {
        "" => default,
        "~" => env.home().clone(),
        path if path.starts_with("~/") || path.starts_with("~\\") => env.expand(path),
        path => env.cwd().join(PathBuf::from(path)),
    };
    let files = Aigrep::export_removed(env, &folder)
        .map_err(|e| format!("nothing rebuilt: the export failed: {e}"))?;
    let sessions = headless::count(files.len(), "removed session");
    writeln!(output, "exported {sessions} to {}", folder.display())?;
    Ok(true)
}

/// One answer, trimmed; `None` at the end of the input.
fn read_line(input: &mut dyn BufRead) -> io::Result<Option<String>> {
    let mut line = String::new();
    Ok((input.read_line(&mut line)? > 0).then(|| line.trim().to_string()))
}
