Type: grilling
Status: resolved

## Question

How do the actions that leave aig work, per OS and shell?

- **cd on exit.** `aig init <zsh|bash|fish|pwsh>` prints an `aig()` wrapper. aig writes the target
  path to a temp file and the wrapper `cd`s into it. Decide the temp-file naming (per-PID? set via
  env var by the wrapper?), cleanup, how aig *detects* the hook is installed (so it can show the
  hook modal first), and what "append to rc" writes (and whether it's idempotent).
- **Resume.** Restore the terminal, `chdir` into the project, then `exec` the harness command
  (Unix) — but what on Windows, which has no `exec`: spawn and wait? Decide the quoting/templating
  of `{id}` and what happens if the harness binary isn't on `PATH`.
- **`o` pane.** tmux (`split-window -c`) vs zellij (`run`/`action new-pane --cwd`) detection, the
  fallback when neither runs, and Windows Terminal (`wt -d`)?
- **`e` editor.** `$VISUAL` → `$EDITOR` → platform opener. GUI editors (`code`) vs terminal editors
  (must suspend the TUI).
- **Clipboard.** arboard with an OSC 52 fallback (SSH, devcontainers). Decide how to detect which
  one to use.
- **Exit summary line** on stdout, and how it coexists with the cd temp file.

## Answer

Decided in a grilling session on 2026-12-11. Every recommendation was accepted.

### cd on exit (the shell hook)

- **Handoff.** The `aig()` wrapper that `aig init <shell>` prints creates a temp file (`mktemp` /
  `New-TemporaryFile`), exports `AIGREP_CD_FILE=<path>`, and runs the real binary (`command aig`, or
  the application lookup on pwsh). After aig exits, it `cd`s into the path in the file if the file
  isn't empty, then deletes the file. aig writes the file only when `AIGREP_CD_FILE` is set, and never
  creates or deletes it.
- **Detection.** The hook counts as active when `AIGREP_CD_FILE` is set in aig's own environment.
  That answers "will a cd work on this run?", which checking the rc file doesn't.
- **The rc line.** When `aig` is on `PATH`, the rc gets `eval "$(aig init <shell>)"`
  (`aig init fish | source`, pwsh `Invoke-Expression`). Otherwise (npx-only users) it gets the static
  wrapper body between `# >>> aigrep >>>` / `# <<< aigrep <<<`. That wrapper calls `aig` if it is on
  `PATH` and `npx -y aigrep` if not, so nothing runs at shell startup.
- **rc files.**
  - zsh: `${ZDOTDIR:-~}/.zshrc`
  - bash: `~/.bashrc` on Linux, `~/.bash_profile` on macOS
  - fish: `~/.config/fish/config.fish`
  - pwsh: `$PROFILE.CurrentUserAllHosts`, created along with its folder if missing. PowerShell 7
    (`Documents\PowerShell\profile.ps1`) and Windows PowerShell 5.1
    (`Documents\WindowsPowerShell\profile.ps1`) use the same wrapper. aig picks the file from the
    parent process name (`pwsh.exe` / `powershell.exe`), defaults to 7's, and shows the exact path in
    the modal.
  - The first tab in the modal is the shell in `$SHELL`. On Windows it is always pwsh. The prototype
    gains a pwsh tab.
- **Append only once.** Before writing, aig checks the file for the marker, or for any line holding
  `aig init` or `aigrep init` (a hook added by hand counts). If either is there, it writes nothing. aig
  never rewrites or removes an existing block. This is the only file aig ever writes outside its own
  data dir, and only when the user asks for it in the modal.
- **`enter` when the hook isn't active** (`AIGREP_CD_FILE` unset):
  - hook not in the rc: open the hook modal. After `enter` appends it, copy the path and toast
    `added to <rc> · path copied · start aig with "aig" in a new shell`.
  - hook in the rc, but this aig was started without it (`npx aigrep`, the bare binary): skip the
    modal, copy the path, and toast `this aig didn't start through the hook · path copied · run "aig"`.
  - The prototype's `added to <rc> · on exit: cd <path>` toast is wrong and gets fixed.
- **Shells.** v1 supports zsh, bash, fish and pwsh. `aig init <other>` exits non-zero with
  `unsupported shell · supported: zsh bash fish pwsh`. Users of other shells (cmd.exe included) get
  the copy fallback above. cmd was ruled out because it has no functions and no rc file: an `aig.cmd`
  would collide with npm's `aig.cmd` shim, and a `doskey` macro would need the registry `AutoRun` key.

### Resume

- **Running the command.** The template (variables set by
  [Adapter trait and session model](30-adapter-trait-and-session-model.md)) is split into argv with
  shell-words rules, and values are filled in for each argument *after* splitting, so spaces in an id
  or path are safe. It runs with no shell in between, so user aliases don't apply.
- **Missing binary.** Before leaving the TUI, aig looks up `argv[0]` on `PATH` (`which`). If it is
  missing, aig stays in the TUI and shows the warn toast `<bin> isn't on PATH · c copies the command`.
- **Unix:** restore the terminal, `chdir` to the project, `exec`.
- **Windows:** restore the terminal, `chdir`, spawn, wait (ignoring Ctrl-C in aig while the child
  runs), and exit with the child's exit code.
- **The shell ends up in the project.** When the hook is active, aig writes the project to
  `AIGREP_CD_FILE` before the exec or spawn, which replaces any pending cd. It writes nothing for
  "resume in ~".
- **Orphans.** A new per-session flag, `resume_needs_project` (its shape is up to the adapter model),
  covers harnesses that resume only from the project folder: Gemini CLI, Factory Droid, Aider, and
  probably Qwen Code. When it is set on an orphan, the orphan modal's `[r] resume in ~` is drawn faint
  with the reason `<harness> resumes only from the project folder`.

### `o` pane

- Detection order:
  1. `$TMUX`: `tmux split-window -h -c <dir> [cmd…]`
  2. `$ZELLIJ`: `zellij action new-pane --cwd <dir> [-- cmd…]`
  3. `$WT_SESSION`: `wt -w 0 sp -d <dir> [cmd…]`
  4. `$WEZTERM_PANE`: `wezterm cli split-pane --cwd <dir> [-- cmd…]`
- kitty is left out, because it needs remote control enabled. aig keeps running after `o`.
- With none of these, `o` (and the resume modal's `[o]`) is drawn faint with the reason
  `needs tmux, zellij, Windows Terminal or WezTerm`.

### `e` editor

- Lookup order: `editor` in `config.toml`, then `$VISUAL`, then `$EDITOR`, then the platform opener
  (`open` / `xdg-open` / `explorer`). The value is split with shell-words, so `code --wait` works.
- If the program's basename is on a known GUI list (`code`, `code-insiders`, `cursor`, `zed`, `subl`,
  `windsurf`, `idea`, the platform openers…), aig spawns it detached and shows a toast.
- Anything else is treated as a terminal editor: aig suspends the TUI (leaves the alternate screen
  and raw mode), runs the editor, waits for it, then restores the TUI and redraws.

### Clipboard

- Use OSC 52 when `$SSH_CONNECTION`/`$SSH_TTY` is set, or on Linux with neither `$DISPLAY` nor
  `$WAYLAND_DISPLAY` (devcontainers).
- Otherwise use arboard. If arboard returns an error, fall back to OSC 52.
- On Linux, also send OSC 52 every time, because arboard's contents can disappear when aig exits if
  no clipboard manager is running.
- Inside tmux, send plain OSC 52. The default `set-clipboard external` forwards it.
- An OSC 52-only copy shows the toast `copied · via terminal`.

### Exit summary

- Printed to stdout on a normal TUI quit, only when stdout is a TTY. The headless CLI never prints
  it. It doesn't affect the cd file, which is a separate channel.
- `· cd <path>` is appended when a cd is pending.
- On resume, `aigrep · resuming <session> in <harness> · <dir>` is printed in its place, just before
  the exec or spawn.
- If this run appended the hook, the summary ends `· added hook to <rc>` instead of
  `nothing changed`, and the Quit modal says `aig only added the shell hook to <rc>`.
