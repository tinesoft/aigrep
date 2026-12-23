# 07: Launch modal before a rebuild that drops removed sessions

**What to build:** at launch, when the core reports a format mismatch with removed sessions, the TUI shows the modal synced in ticket 02: export first (folder prompt, then rebuild), rebuild, or quit (Index untouched). The existing "index format changed · rebuilding" splash stays for the silent case.

**Blocked by:** 02, 04

**Status:** ready-for-agent

- [ ] Modal with export / rebuild / quit
- [ ] Export runs before the rebuild and reports where the files went
- [ ] Quit leaves the Index untouched
- [ ] TUI harness tests

## Comments
