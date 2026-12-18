# 03: Index refresh rules

**What to build:** every tool call sees a reasonably fresh Index without making the MCP host wait. A call skips the rescan if the last one finished under 30 s ago, otherwise it starts one (or joins the running one) and waits at most 2 s. Then it answers from the Index as it stands and says when indexing is still under way.

See the [MCP server spec](../spec.md) and [ADR 0003](../../../docs/adr/0003-mcp-server-is-a-separate-rust-binary.md). Spec §2 "Index refresh".

**Blocked by:** 02

**Status:** ready-for-agent

- [ ] Only one rescan runs per process; calls read through a reader
- [ ] A call during a running rescan waits for it, up to 2 s
- [ ] No rescan if the last one finished under 30 s ago
- [ ] Otherwise the call starts one and waits up to 2 s
- [ ] When a rescan is still running after the wait, the result has `indexing: true` and the text warns "⚠ aigrep is still indexing; results may be incomplete."
- [ ] A cold Index (first run) returns partial results instead of blocking
- [ ] A failed rescan is logged to stderr and never fails a call
- [ ] No file watcher runs
- [ ] Tests with an injected clock and a slow adapter cover: no rescan under 30 s, waiting for a running rescan, `indexing: true` on a cold Index
