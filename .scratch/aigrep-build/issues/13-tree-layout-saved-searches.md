# 13: Tree layout with saved and recent searches

**What to build:** Layout `3`: harness → project → session → hit, with a project panel showing whether the folder exists and the actions available, plus saved and recent searches.

See the [aigrep v1 spec](../../aigrep/spec.md).

**Blocked by:** 10

**Status:** ready-for-agent

- [ ] Tree and project panel as in `drawTree`, actions disabled when unavailable, with the resume command or reason or the aikill line
- [ ] `ctrl-s` saves the current query to config; recent searches kept; both load on click and appear on the Start screen
- [ ] Snapshot tests
