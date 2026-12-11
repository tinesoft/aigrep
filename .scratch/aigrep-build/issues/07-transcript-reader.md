# 07: Transcript reader

**What to build:** `v`/`space` on a hit opens the transcript reader at that message: role glyphs, wrapped prose, collapsed tool calls, shell, diffs and code, a hit map, and hit-to-hit navigation.

See the [aigrep v1 spec](../../aigrep/spec.md).

**Blocked by:** 06

**Status:** ready-for-agent

- [ ] Header with harness, project, branch, model, date, duration, id, message count and resume command or reason
- [ ] Body at most 112 columns, rendering each role as the prototype's `drawTranscript`; current message on `sel` with `▌`/`▏`
- [ ] Hit map on the right edge, clickable; `n`/`N`, `j`/`k`, `PageDown`/`space`
- [ ] Subagent sessions show `↳ subagent of <parent id>`
- [ ] Truncated messages show "… truncated · R reveals full"
- [ ] `esc` returns to the previous layout
- [ ] Snapshot tests
