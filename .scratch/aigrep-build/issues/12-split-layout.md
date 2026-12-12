# 12: Split layout

**What to build:** Layout `2`: facets, hits and a live transcript side by side, where ticking a facet rewrites the query text.

See the [aigrep v1 spec](../../aigrep/spec.md).

**Blocked by:** 07

**Status:** resolved

- [x] Three panes as in `drawSplit`: facet sections with counts, hit list, live transcript with header
- [x] Toggling a checkbox or radio rewrites the query and re-runs it
- [x] `f` and `←`/`→` move focus; the focused pane gets the accent border
- [x] Snapshot tests
