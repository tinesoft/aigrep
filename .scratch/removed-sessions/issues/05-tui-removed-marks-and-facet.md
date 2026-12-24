# 05: Mark removed sessions in the TUI

**What to build:** results and reader show the removed mark; resume and reveal are off with their reason; the `removed:` facet is in completion and help. Copy and glyphs exactly as synced in ticket 02.

**Blocked by:** 02, 03

**Status:** resolved

- [x] Mark in results (every layout) and in the reader
- [x] Resume and reveal off with the one-line reason
- [x] `removed:` facet completion and help
- [x] Removed count where the design puts it (Start screen / Sources)
- [x] TUI harness tests

## Comments

- Defined once: `aigrep_core::actions::REMOVED_WHY` ("removed from its store", also what `aigrep-mcp` gives), and
  `REMOVED_MARK` next to 06's `REMOVED_GLYPH` in `crates/aigrep/src/ui/text.rs`.
- Counts, on 06's fields: `IndexStats::removed` (the Index block, as the Sources title bar) and `Source::removed` (the
  Sources detail line). Sources now reloads its rows after each rescan, so the two agree while it is open.
- Facet completion is the design's values line (`facet_hint` in `ui/text.rs`): in the search box and on the Start screen,
  for every facet.
- Not in the design, chosen here: a harness whose stores are all gone keeps its session count in Sources, next to
  `not found`; a truncated message of a removed session reads `… truncated`, without `R reveals full`, and `R` then says
  "can't reveal the full text · removed from its store, and the index only has it truncated"; on narrow terminals the
  Split pane's title drops `· live` and the Start screen's facet line drops its last examples, to make room.
- An open reader and Split's transcript show the mark as soon as a rescan finds their session removed.
- Tests: `crates/aigrep/tests/removed.rs`, on `Harness::with_removed`.
