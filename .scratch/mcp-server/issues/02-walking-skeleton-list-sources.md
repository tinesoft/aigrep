# 02: Walking skeleton: `aigrep-mcp` serves `list_sources`

**What to build:** a new `aigrep-mcp` binary that an MCP host can launch over stdio, answering `list_sources` with the same data and table as `aigrep sources`. This proves the whole stack: the `rmcp` server, tokio kept out of the core (core calls on `spawn_blocking`), the injectable `Env` and clock, and an in-process test harness on the fixture corpus that every later tool ticket reuses.

See the [MCP server spec](../spec.md) and [ADR 0003](../../../docs/adr/0003-mcp-server-is-a-separate-rust-binary.md). Spec §1 (crate), §2, §3, §4 `list_sources`, §7. The workspace's `rust-version` is already 1.88, per ADR 0003.

**Blocked by:** 01

**Status:** ready-for-agent

- [ ] New binary crate `aigrep-mcp` in the workspace, with the same metadata as `aigrep` (keywords include `mcp`)
- [ ] `Server::new(env, clock)` builds the server; `main` hands it to the stdio transport
- [ ] `--version` and `--help` are the only flags; stdout carries only protocol frames, logs go to stderr
- [ ] `initialize` never waits on indexing; one incremental rescan starts in the background once the transport connects, and a failure goes to stderr only
- [ ] `list_sources` returns `{ indexedAt, indexing, sources: [...] }` matching `aigrep sources --json`, with text matching `aigrep sources`
- [ ] The tool has `readOnlyHint: true`, `destructiveHint: false`, `idempotentHint: true`, `openWorldHint: false`, and an input and output schema
- [ ] In-process integration test: an `rmcp` client over an in-memory duplex against the fixture corpus (`AIGREP_HOME` in a tempdir, `TZ=UTC`); `tools/list`, `structuredContent` validates against `outputSchema`, text snapshot
- [ ] Read-only guard: the fixture Stores are unchanged after the tool runs
- [ ] `cargo clippy -D warnings` and `cargo test` cover the new crate
