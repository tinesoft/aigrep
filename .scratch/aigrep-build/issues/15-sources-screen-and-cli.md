# 15: Sources screen and `aig sources`

**What to build:** `i` shows all 19 harnesses with their support level, store, counts, size, last indexed time and status, and why something is missing; `aig sources [--json]` prints the same.

See the [aigrep v1 spec](../../aigrep/spec.md).

**Blocked by:** 05, 06

**Status:** ready-for-agent

- [ ] Table and detail block as in `drawSources`; not-found rows faint with blended chips
- [ ] Adapter warnings aggregated per adapter and shown
- [ ] `enter` reindexes one harness
- [ ] Watching shown faint when the watcher fell back to polling
- [ ] `aig sources` plain text and `--json`
- [ ] Snapshot and binary tests
