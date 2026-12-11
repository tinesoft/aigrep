# 06: TUI: chrome, Start and Results

**What to build:** Running `aig` with no arguments opens the TUI: the Start screen, then Results as the user types, with the shared chrome around them. It looks exactly like the prototype at 132×40 and degrades gracefully below that.

See the [aigrep v1 spec](../../aigrep/spec.md).

**Blocked by:** 04

**Status:** resolved

- [x] An `App` state machine (ported from aikill) taking key, mouse and tick events, with a modal stack and a per-frame hit-test list
- [x] Theme tokens, chips and accents ported from aikill and the prototype; dark/light and teal/indigo/amber remembered in `~/.aigrep/config.toml`
- [x] Header, query box with token highlighting, mode switch and hit count, hint row, status bar, toasts, as in the prototype's `draw*` methods
- [x] Start screen with suggestions, saved and recent columns and layout shortcuts
- [x] Results: group/session/hit/more rows, relevance meters, context strip, lower band; `g` grouping, `s` sort, fold, load more, `n`/`N`; empty, no-hit and regex-error states
- [x] Help and Quit modals; "terminal too small" below the minimum size
- [x] Every row, chip, mode, stat and modal key clickable
- [x] `insta` snapshots of each screen and modal with `TestBackend` at 132×40, over a core opened on fixtures

## Resolution

- Layout keys `2`–`4`, `i` and the sessions/projects/harnesses stats open Results until Split,
  Tree, Timeline and Sources land (tickets 12–15). `enter`, `r`, `e`, `v`… show in the hints but
  act from tickets 07, 09 and 10.
- The Index block's `watching` row reads `off · rescans on start` until the watcher (ticket 08).
- Empty saved/recent columns on Start say `ctrl-s saves a search` / `your searches show up here`
  (the prototype has no empty state). `ctrl-c` quits from anywhere (Start has no `q`).
- Core gained `Aigrep::stats()` and `Aigrep::session_messages(&key)`.
