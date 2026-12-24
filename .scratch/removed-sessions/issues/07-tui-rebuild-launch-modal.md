# 07: Launch modal before a rebuild that drops removed sessions

**What to build:** at launch, when the core reports a format mismatch with removed sessions, the TUI shows the modal synced in ticket 02: export first (folder prompt, then rebuild), rebuild, or quit (Index untouched). The existing "index format changed · rebuilding" splash stays for the silent case.

**Blocked by:** 02, 04

**Status:** resolved

- [x] Modal with export / rebuild / quit
- [x] Export runs before the rebuild and reports where the files went
- [x] Quit leaves the Index untouched
- [x] TUI harness tests

## Comments

- The modal is `app::RebuildPrompt`, not an `App` modal: an `App` needs an open Index, and while this one is up nothing
  has the Index open. `tui.rs` opens it with `Aigrep::open_dropping_removed` once the user has answered, then the usual
  splash runs and a toast says what was dropped, or where the files went. As for any rebuild, the splash returns to the
  start screen (or the last layout), where the prototype goes to the results.
- New in the core: `Aigrep::describe_removed(&env)` (removed sessions per harness, how many others, an example file
  name), read from the refused Index without touching it, and `Error::CantWrite`, which tells a folder that can't be
  written from any other reason for a failed export.
- A damaged Index (`AtStake::Unreadable`) gets a variant the design doesn't show: `r` rebuild or `q` quit. Its copy is
  for the maintainer to confirm in the artifact.
- Keys typed before the modal shows are dropped, so that a search typed ahead can't answer it (`r` rebuilds).
- Without a terminal on stdin, `aigrep` refuses as before.
