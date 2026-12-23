# 06: Removed setting and cleanup in the TUI

**What to build:** the Settings `removed` row with its confirmation when switching to `delete`; the cleanup action in Sources and the command palette with its confirmation; the toast after a `config.toml` edit dropped sessions. As synced in ticket 02.

**Blocked by:** 02, 03

**Status:** ready-for-agent

- [ ] Settings › Index `removed` row; switching to `delete` confirms with the count
- [ ] Sources cleanup action and palette entry, confirmed, toast with the count after
- [ ] Toast when a rescan applied a hand-edited `removed = "delete"`
- [ ] TUI harness tests

## Comments
