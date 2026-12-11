# 10: Resume, pane, editor and orphans

**What to build:** `r` resumes the session in its own harness from the resume modal, `o` opens a new terminal pane, `e` opens an editor, and sessions whose project folder is gone open the orphan modal instead.

See the [aigrep v1 spec](../../aigrep/spec.md).

**Blocked by:** 09

**Status:** ready-for-agent

- [ ] Resume modal as in the prototype; sessions that can't resume show the reason in the hint row and as a toast
- [ ] The command template is split with shell-words and placeholders filled per argument; `argv[0]` checked on `PATH` before leaving the TUI
- [ ] The project is written to the cd file before running; `exec` on Unix, spawn/wait with the exit code passed through on Windows; the resume summary line is printed
- [ ] Panes: tmux, zellij, Windows Terminal, WezTerm in that order; otherwise `o` is faint with the reason
- [ ] Editor lookup: config, `$VISUAL`, `$EDITOR`, platform opener; known GUI editors detached, others suspend the TUI
- [ ] Orphans detected by checking each distinct project at startup; orphan modal with `npx aikill`, copy path, and `resume in ~` faint for from-project harnesses
- [ ] `(no project)` sessions have cd, editor and pane off and are never orphans
- [ ] Tests assert the returned effects for each case
