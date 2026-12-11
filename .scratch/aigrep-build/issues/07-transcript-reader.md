# 07: Transcript reader

**What to build:** `v`/`space` on a hit opens the transcript reader at that message: role glyphs, wrapped prose, collapsed tool calls, shell, diffs and code, a hit map, and hit-to-hit navigation.

See the [aigrep v1 spec](../../aigrep/spec.md).

**Blocked by:** 06

**Status:** resolved

- [x] Header with harness, project, branch, model, date, duration, id, message count and resume command or reason
- [x] Body at most 112 columns, rendering each role as the prototype's `drawTranscript`; current message on `sel` with `▌`/`▏`
- [x] Hit map on the right edge, clickable; `n`/`N`, `j`/`k`, `PageDown`/`space`
- [x] Subagent sessions show `↳ subagent of <parent id>`
- [x] Truncated messages show "… truncated · R reveals full"
- [x] `esc` returns to the previous layout
- [x] Snapshot tests
