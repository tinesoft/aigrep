# 06: TUI: chrome, Start and Results

**What to build:** Running `aig` with no arguments opens the TUI: the Start screen, then Results as the user types, with the shared chrome around them. It looks exactly like the prototype at 132×40 and degrades gracefully below that.

See the [aigrep v1 spec](../../aigrep/spec.md).

**Blocked by:** 04

**Status:** ready-for-agent

- [ ] An `App` state machine (ported from aikill) taking key, mouse and tick events, with a modal stack and a per-frame hit-test list
- [ ] Theme tokens, chips and accents ported from aikill and the prototype; dark/light and teal/indigo/amber remembered in `~/.aigrep/config.toml`
- [ ] Header, query box with token highlighting, mode switch and hit count, hint row, status bar, toasts, as in the prototype's `draw*` methods
- [ ] Start screen with suggestions, saved and recent columns and layout shortcuts
- [ ] Results: group/session/hit/more rows, relevance meters, context strip, lower band; `g` grouping, `s` sort, fold, load more, `n`/`N`; empty, no-hit and regex-error states
- [ ] Help and Quit modals; "terminal too small" below the minimum size
- [ ] Every row, chip, mode, stat and modal key clickable
- [ ] `insta` snapshots of each screen and modal with `TestBackend` at 132×40, over a core opened on fixtures
