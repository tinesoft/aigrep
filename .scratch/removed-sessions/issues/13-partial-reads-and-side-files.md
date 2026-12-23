# 13: Tell a partial read apart from a notice, and see side files in the guard

**What to build:** what the check of ticket 11 found at 860c381 (1 and 2 reproduced).

See the [spec](../spec.md), "What counts as removed" and "Rebuilds".

**Blocked by:** 11

**Status:** ready-for-agent

- [x] 1. A warning that lost nothing doesn't make a read partial. Goose and Devin warn when the database schema is newer than aigrep knows, even if every session read fine: today no deleted session of that store is then marked removed, dropped under `delete` or cleaned up, the guard says the store can't be read, and the store is read again at every rescan (2.3 s against 12 ms on 3,005 sessions)
- [x] 2. When an adapter knows which sessions it couldn't read (Zed's unknown-version and corrupt threads), only those stay as they are: other sessions deleted from the same file are removed as usual
- [ ] 3. The guard sees the side files of a session made of several files (opencode's legacy tree, Copilot CLI, Grok Build, Kiro): unreadable or deleted beside an unchanged main file, the session is asked about when a rebuild would lose its messages. The spec's "a session can't have left any other" is corrected
- [ ] 4. Counting for the switch to `delete` doesn't read stores on the UI thread (`choose_removed` in `app/cleanup.rs`)
- [ ] Still true: findings 1–7 of ticket 11, and a format change with nothing at stake stays silent
- [ ] Tests

## Comments
