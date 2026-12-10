Type: grilling
Status: open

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
