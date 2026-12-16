//! The shell hook that lets `enter` cd the user's shell on exit (part of the actions model):
//! the `aigrep()` wrapper `aigrep init <shell>` prints, the line or block appended to the rc file,
//! which rc file each shell reads, and whether a file already holds a hook. Pure: reading and
//! writing files is the binary's job.
//!
//! The handoff: the wrapper makes a temp file, runs the real `aigrep` with `AIGREP_CD_FILE` set to
//! it, then `cd`s into the path aigrep wrote there (if any) and deletes it. aigrep only writes that file,
//! and only when the variable is set, so the hook is active exactly when it is set.

use std::path::PathBuf;

use crate::Env;

/// The variable the wrapper sets to the temp file aigrep writes the target folder to.
pub const CD_FILE_VAR: &str = "AIGREP_CD_FILE";

/// Opening and closing markers of the block aigrep appends to an rc file.
pub const BEGIN: &str = "# >>> aigrep >>>";
pub const END: &str = "# <<< aigrep <<<";

/// What `aigrep init <other>` says.
pub const UNSUPPORTED: &str = "unsupported shell · supported: zsh bash fish pwsh";

/// A shell the hook supports, in the modal's tab order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Shell {
    Zsh,
    Bash,
    Fish,
    Pwsh,
}

impl Shell {
    pub const ALL: [Shell; 4] = [Shell::Zsh, Shell::Bash, Shell::Fish, Shell::Pwsh];

    pub fn name(self) -> &'static str {
        match self {
            Shell::Zsh => "zsh",
            Shell::Bash => "bash",
            Shell::Fish => "fish",
            Shell::Pwsh => "pwsh",
        }
    }

    /// `zsh`, `bash`, `fish`, `pwsh` (also `powershell`), case-insensitive.
    pub fn from_name(name: &str) -> Option<Shell> {
        match name.to_ascii_lowercase().as_str() {
            "zsh" => Some(Shell::Zsh),
            "bash" => Some(Shell::Bash),
            "fish" => Some(Shell::Fish),
            "pwsh" | "powershell" => Some(Shell::Pwsh),
            _ => None,
        }
    }

    /// The line that installs the hook when `aigrep` is on `PATH`.
    pub fn init_line(self) -> String {
        match self {
            Shell::Fish => "aigrep init fish | source".into(),
            Shell::Pwsh => "Invoke-Expression (& aigrep init pwsh | Out-String)".into(),
            sh => format!("eval \"$(aigrep init {})\"", sh.name()),
        }
    }

    /// The `aigrep()` wrapper `aigrep init <shell>` prints. It runs `aigrep` from `PATH`, or `npx -y @aigrep/cli`
    /// when there is none, so the same text also works as the static rc block.
    pub fn wrapper(self) -> String {
        match self {
            Shell::Zsh => posix_wrapper("whence -p aigrep"),
            Shell::Bash => posix_wrapper("type -P aigrep"),
            Shell::Fish => FISH.into(),
            Shell::Pwsh => PWSH.into(),
        }
    }

    /// What aigrep appends to the rc file: the [`init_line`](Self::init_line) when `aigrep` is on
    /// `PATH`, else the whole [`wrapper`](Self::wrapper), between [`BEGIN`] and [`END`].
    pub fn rc_block(self, aigrep_on_path: bool) -> String {
        let body = if aigrep_on_path {
            self.init_line()
        } else {
            self.wrapper().trim_end().to_string()
        };
        format!("{BEGIN}\n{body}\n{END}\n")
    }
}

fn posix_wrapper(which: &str) -> String {
    format!(
        r#"aigrep() {{
  local aigrep_cd_file aigrep_status
  aigrep_cd_file="$(mktemp -t aigrep-cd.XXXXXX)" || return
  if {which} >/dev/null 2>&1; then
    AIGREP_CD_FILE="$aigrep_cd_file" command aigrep "$@"
  else
    AIGREP_CD_FILE="$aigrep_cd_file" npx -y @aigrep/cli "$@"
  fi
  aigrep_status=$?
  if [ -s "$aigrep_cd_file" ]; then
    builtin cd -- "$(cat "$aigrep_cd_file")"
  fi
  rm -f -- "$aigrep_cd_file"
  return $aigrep_status
}}
"#
    )
}

const FISH: &str = r#"function aigrep --description 'aigrep: cd into the picked project on exit'
    set -l aigrep_cd_file (mktemp -t aigrep-cd.XXXXXX); or return
    if command -q aigrep
        AIGREP_CD_FILE=$aigrep_cd_file command aigrep $argv
    else
        AIGREP_CD_FILE=$aigrep_cd_file npx -y @aigrep/cli $argv
    end
    set -l aigrep_status $status
    if test -s "$aigrep_cd_file"
        cd (cat "$aigrep_cd_file")
    end
    rm -f -- "$aigrep_cd_file"
    return $aigrep_status
end
"#;

const PWSH: &str = r#"function aigrep {
    $aigrepCdFile = (New-TemporaryFile).FullName
    $aigrepBin = Get-Command -Name aigrep -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    $aigrepPrevious = $env:AIGREP_CD_FILE
    $env:AIGREP_CD_FILE = $aigrepCdFile
    try {
        if ($aigrepBin) { & $aigrepBin.Source @args } else { & npx -y @aigrep/cli @args }
    } finally {
        $env:AIGREP_CD_FILE = $aigrepPrevious
        $aigrepTarget = Get-Content -LiteralPath $aigrepCdFile -Raw -Encoding UTF8 -ErrorAction SilentlyContinue
        Remove-Item -LiteralPath $aigrepCdFile -Force -ErrorAction SilentlyContinue
        if ($aigrepTarget) { Set-Location -LiteralPath $aigrepTarget }
    }
}
"#;

/// Whether an rc file already holds a hook: the marker, or any line running `aigrep init` (a
/// hook added by hand counts).
pub fn has_hook(rc: &str) -> bool {
    rc.contains(BEGIN) || rc.lines().any(|l| l.contains("aigrep init"))
}

/// The text to append to an rc file holding `existing` (`None`: the file doesn't exist), or
/// `None` when it already has a hook. Never rewrites what is there.
pub fn append_text(existing: Option<&str>, block: &str) -> Option<String> {
    match existing {
        Some(rc) if has_hook(rc) => None,
        None | Some("") => Some(block.to_string()),
        Some(rc) if rc.ends_with('\n') => Some(format!("\n{block}")),
        Some(_) => Some(format!("\n\n{block}")),
    }
}

/// The OS, for picking rc files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Linux,
    MacOs,
    Windows,
}

impl Platform {
    pub fn current() -> Platform {
        if cfg!(windows) {
            Platform::Windows
        } else if cfg!(target_os = "macos") {
            Platform::MacOs
        } else {
            Platform::Linux
        }
    }
}

/// The user's shell: from `$SHELL`, and always pwsh on Windows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoginShell {
    Supported(Shell),
    /// A shell with no hook (nu, elvish, xonsh, …), by name: `enter` copies the path instead.
    Unsupported(String),
    /// `$SHELL` is unset.
    Unknown,
}

impl LoginShell {
    pub fn detect(env: &Env, platform: Platform) -> LoginShell {
        if platform == Platform::Windows {
            return LoginShell::Supported(Shell::Pwsh);
        }
        let Some(path) = env.var("SHELL") else {
            return LoginShell::Unknown;
        };
        let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
        let name = name.strip_suffix(".exe").unwrap_or(name);
        match Shell::from_name(name) {
            Some(sh) => LoginShell::Supported(sh),
            None => LoginShell::Unsupported(name.to_string()),
        }
    }

    /// The modal's shell tabs: the login shell first, then the others in [`Shell::ALL`] order.
    pub fn tabs(&self) -> Vec<Shell> {
        let first = match self {
            LoginShell::Supported(sh) => Some(*sh),
            _ => None,
        };
        first
            .into_iter()
            .chain(Shell::ALL.into_iter().filter(|s| Some(*s) != first))
            .collect()
    }
}

/// The rc file the hook goes in.
///
/// zsh `${ZDOTDIR:-~}/.zshrc`; bash `~/.bashrc` (`~/.bash_profile` on macOS); fish
/// `${XDG_CONFIG_HOME:-~/.config}/fish/config.fish`; pwsh `$PROFILE.CurrentUserAllHosts`:
/// `~/.config/powershell/profile.ps1` off Windows, `Documents\PowerShell\profile.ps1` on Windows
/// (`Documents\WindowsPowerShell\profile.ps1` when running under Windows PowerShell 5.1).
pub fn rc_file(shell: Shell, platform: Platform, env: &Env) -> PathBuf {
    let home = env.home();
    match shell {
        Shell::Zsh => env
            .var("ZDOTDIR")
            .map_or_else(|| home.clone(), PathBuf::from)
            .join(".zshrc"),
        Shell::Bash if platform == Platform::MacOs => home.join(".bash_profile"),
        Shell::Bash => home.join(".bashrc"),
        Shell::Fish => env
            .var("XDG_CONFIG_HOME")
            .map_or_else(|| home.join(".config"), PathBuf::from)
            .join("fish/config.fish"),
        Shell::Pwsh if platform == Platform::Windows => {
            let folder = if windows_powershell(env) {
                "WindowsPowerShell"
            } else {
                "PowerShell"
            };
            home.join("Documents").join(folder).join("profile.ps1")
        }
        Shell::Pwsh => home.join(".config/powershell/profile.ps1"),
    }
}

/// Whether aigrep runs under Windows PowerShell 5.1 rather than PowerShell 7: 5.1 puts its own user
/// module folder (`Documents\WindowsPowerShell\Modules`) first in `PSModulePath`; 7 puts
/// `Documents\PowerShell\Modules` first.
fn windows_powershell(env: &Env) -> bool {
    env.var("PSModulePath")
        .and_then(|p| p.split(';').next())
        .is_some_and(|first| first.contains("WindowsPowerShell"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(vars: &[(&str, &str)]) -> Env {
        Env::new(
            PathBuf::from("/home/u"),
            PathBuf::from("/home/u/.local/share"),
            vars.iter().map(|(k, v)| (k.to_string(), v.to_string())),
        )
    }

    #[test]
    fn rc_files_per_shell_and_os() {
        let e = env(&[]);
        let rc = |sh, os| rc_file(sh, os, &e);
        assert_eq!(
            rc(Shell::Zsh, Platform::Linux),
            PathBuf::from("/home/u/.zshrc")
        );
        assert_eq!(
            rc(Shell::Bash, Platform::Linux),
            PathBuf::from("/home/u/.bashrc")
        );
        assert_eq!(
            rc(Shell::Bash, Platform::MacOs),
            PathBuf::from("/home/u/.bash_profile")
        );
        assert_eq!(
            rc(Shell::Fish, Platform::MacOs),
            PathBuf::from("/home/u/.config/fish/config.fish")
        );
        assert_eq!(
            rc(Shell::Pwsh, Platform::Linux),
            PathBuf::from("/home/u/.config/powershell/profile.ps1")
        );
        assert_eq!(
            rc(Shell::Pwsh, Platform::Windows),
            PathBuf::from("/home/u/Documents/PowerShell/profile.ps1")
        );
    }

    #[test]
    fn zdotdir_and_windows_powershell_move_the_rc_file() {
        let zsh = rc_file(Shell::Zsh, Platform::Linux, &env(&[("ZDOTDIR", "/z")]));
        assert_eq!(zsh, PathBuf::from("/z/.zshrc"));
        let ps51 = env(&[(
            "PSModulePath",
            r"C:\Users\u\Documents\WindowsPowerShell\Modules;C:\Program Files\WindowsPowerShell\Modules",
        )]);
        assert_eq!(
            rc_file(Shell::Pwsh, Platform::Windows, &ps51),
            PathBuf::from("/home/u/Documents/WindowsPowerShell/profile.ps1")
        );
    }

    #[test]
    fn the_login_shell_comes_first_and_windows_is_always_pwsh() {
        let fish = LoginShell::detect(&env(&[("SHELL", "/usr/bin/fish")]), Platform::Linux);
        assert_eq!(fish, LoginShell::Supported(Shell::Fish));
        assert_eq!(
            fish.tabs(),
            [Shell::Fish, Shell::Zsh, Shell::Bash, Shell::Pwsh]
        );
        let win = LoginShell::detect(&env(&[("SHELL", "/usr/bin/bash")]), Platform::Windows);
        assert_eq!(win.tabs()[0], Shell::Pwsh);
        let nu = LoginShell::detect(&env(&[("SHELL", "/opt/bin/nu")]), Platform::MacOs);
        assert_eq!(nu, LoginShell::Unsupported("nu".into()));
        assert_eq!(nu.tabs(), Shell::ALL);
        assert_eq!(
            LoginShell::detect(&env(&[]), Platform::Linux),
            LoginShell::Unknown
        );
    }

    #[test]
    fn a_marker_or_any_init_line_counts_as_a_hook() {
        assert!(has_hook("x\n# >>> aigrep >>>\n…"));
        assert!(has_hook("alias ll='ls -l'\neval \"$(aigrep init zsh)\"\n"));
        assert!(has_hook("aigrep init fish | source\n"));
        assert!(!has_hook("alias aigrep='aigrep'\n"));
    }

    #[test]
    fn appending_happens_once_and_keeps_the_file() {
        let block = Shell::Zsh.rc_block(true);
        assert_eq!(
            block,
            "# >>> aigrep >>>\neval \"$(aigrep init zsh)\"\n# <<< aigrep <<<\n"
        );
        assert_eq!(append_text(None, &block), Some(block.clone()));
        assert_eq!(
            append_text(Some("x=1\n"), &block),
            Some(format!("\n{block}"))
        );
        assert_eq!(
            append_text(Some("x=1"), &block),
            Some(format!("\n\n{block}"))
        );
        let after = format!("x=1\n\n{block}");
        assert_eq!(append_text(Some(&after), &block), None);
    }

    #[test]
    fn the_static_block_holds_the_wrapper_with_the_npx_fallback() {
        let block = Shell::Fish.rc_block(false);
        assert!(block.starts_with("# >>> aigrep >>>\nfunction aigrep"));
        assert!(block.contains("npx -y @aigrep/cli"));
        assert!(block.ends_with("end\n# <<< aigrep <<<\n"));
        assert_eq!(
            Shell::Pwsh.init_line(),
            "Invoke-Expression (& aigrep init pwsh | Out-String)"
        );
    }
}
