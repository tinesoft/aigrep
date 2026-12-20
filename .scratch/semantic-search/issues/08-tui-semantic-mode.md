# 08: Semantic mode in the TUI

**What to build:** the TUI offers semantic mode once enabled, exactly as the confirmed design shows: `tab` reaches it, it searches on Enter or a 300 ms pause, the watcher embeds new Messages in the background, and coverage, model and size show where the design puts them.

See the [semantic search spec](../spec.md), "Surfaces", and the design diff from ticket 02 (the change to `docs/design/Main.dc.html` in the commit that resolved it; `settingsRows()`, `drawQuery()`, `drawHome()`, `drawStatus()` and the Index block in the lower band).

**Blocked by:** 02, 06, 07

**Status:** ready-for-agent

- [ ] `tab` cycles `literal → regex → fuzzy → semantic` when enabled; greyed with the enable hint when not; no "coming in v1.1" left in `crates/aigrep/src`
- [ ] Semantic searches run on Enter or 300 ms after the last keystroke; `≤200 hits`; "partial" below 100% coverage
- [ ] Background embedding in core on a bounded thread pool (half the cores) at low priority, and the watcher uses it for new Messages; typing stays within ADR 0002 in other modes while it runs
- [ ] Status bar coverage, Start Index block, Settings Semantic row as designed
- [ ] `[search] mode` accepts `semantic`; when semantic is off it starts in literal without rewriting the file
- [ ] Snapshot tests for each new state
