# 08: Editor, new pane and shell hook rows

**What to build:** three rows in the Actions section.
- **Editor (e)** cycles `$EDITOR` (the existing top-level `editor` key left unset), code, zed, nvim and cursor. A custom command already in the file is shown and kept in the cycle.
- **New pane (w)** has auto (the default; today's order: tmux, zellij, Windows Terminal, WezTerm), a named multiplexer (only that one is tried) or off (`w` and "resume in a new pane" show the "no multiplexer" toast). It is saved as `[actions] pane`.
- **Shell hook** shows "active", "in rc · restart shell" or "not installed". Stepping it opens the existing `aig init` modal, or shows "shell hook is active". It isn't saved.

See the [Settings spec](../spec.md), stories 53–56 and 61–63.

**Blocked by:** 02 (Settings screen with theme and accent).

**Status:** ready-for-agent

- [ ] The editor row writes the top-level `editor` key, and `$EDITOR` removes it. A custom value from the file appears as an extra choice and survives a save.
- [ ] `e` opens the project with the chosen editor.
- [ ] Pane `off` makes `w` show the toast. A named multiplexer is the only one `w` asks for, and when it isn't running `w` says it's unavailable. `auto` behaves as today.
- [ ] The shell hook row reflects each hook state, and stepping it opens the init modal or shows the toast.
- [ ] Harness tests assert on the effects `e` and `w` return (seam 2). The v1 spec's story 91 and the exit-action decisions mention the pane setting.
