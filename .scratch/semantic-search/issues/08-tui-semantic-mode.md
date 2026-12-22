# 08: Semantic mode in the TUI

**What to build:** the TUI offers semantic mode once enabled, exactly as the confirmed design shows: `tab` reaches it, it searches on Enter or a 300 ms pause, the watcher embeds new Messages in the background, and coverage, model and size show where the design puts them.

See the [semantic search spec](../spec.md), "Surfaces", and the design diff from ticket 02 (the change to `docs/design/Main.dc.html` in the commit that resolved it; `settingsRows()`, `drawQuery()`, `drawHome()`, `drawStatus()` and the Index block in the lower band).

**Blocked by:** 02, 06, 07

**Status:** resolved

- [x] `tab` cycles `literal → regex → fuzzy → semantic` when enabled; greyed with the enable hint when not; no "coming in v1.1" left in `crates/aigrep/src`
- [x] Semantic searches run on Enter or 300 ms after the last keystroke; `≤200 hits`; "partial" below 100% coverage
- [x] Background embedding in core on a bounded thread pool (half the cores) at low priority, and the watcher uses it for new Messages; typing stays within ADR 0002 in other modes while it runs
- [x] Status bar coverage, Start Index block, Settings Semantic row as designed
- [x] `[search] mode` accepts `semantic`; when semantic is off it starts in literal without rewriting the file
- [x] Snapshot tests for each new state

## Comments

- Core: the live `Indexer` embeds Messages without a vector between commands, one batch (32) at a
  time, on a rayon pool of half the cores (`EmbedPool` in `live.rs`; candle's matmuls and the
  tokenizer run in the pool they are called from), whose threads run at nice 10 on Linux (other
  platforms: the pool size alone bounds it). Embedding becomes due after every rescan, so new
  Messages from the watcher get vectors as they arrive. Each committed batch is
  `IndexEvent::Embedded { messages }`. A reader now shares the writer's loaded Semantic model.
- TUI: `App::semantic()` (re-read on start, every rescan commit and every `Embedded` event);
  `tab`/Settings cycle `literal → regex → fuzzy → semantic` once on. A saved `semantic` mode starts
  in literal while off, and the file keeps it. Semantic searches run on Enter or 300 ms after the
  last keystroke (`SEMANTIC_PAUSE`, checked on each tick); other modes still search as you type.
- Copy and layout from the ticket 02 design diff: `≤200 hits` (at 200 or more hits), `· partial`
  (warn) below 100% coverage, the query box's bottom insets, the Start box's border label, the
  status bar's short index bar with `semantic N%`, the Index block's `semantic` row and Settings'
  `semantic search` row and `match mode` description. The model shows by its manifest id.
- Stepping the Settings `semantic search` row toasts "aigrep turns this on and off from the
  command line": the prototype's demo toast without its "demo only ·" prefix.
- Typing while the indexer embeds: `crates/aigrep/tests/perf.rs`
  `typing_meets_its_budget_while_messages_are_embedded_in_the_background` (release). With the
  real English model: slowest keystroke 27.9 ms, Enter 6.8 ms on 18 cores.
