# 01: Move what both front ends share into the core

**What to build:** the pieces the headless CLI and the MCP server both need live in the core, so the MCP server never depends on the TUI crate. That means the config-aware `Env` (the Index where `[index] location` puts it, as the headless CLI builds it today), the `aigrep sources` text table and JSON records, and the formatting helpers they use (relative "ago" time, byte sizes). Nothing changes for users.

See the [MCP server spec](../spec.md) and [ADR 0003](../../../docs/adr/0003-mcp-server-is-a-separate-rust-binary.md). Spec §2 "Configuration", §4 `list_sources`.

**Blocked by:** None (can start immediately)

**Status:** resolved

- [x] The headless CLI builds its `Env` through the core's config-aware constructor
- [x] The sources table and per-Harness JSON come from the core; the CLI only writes them out
- [x] The TUI and the sources output share one implementation of the "ago" and byte-size helpers
- [x] `aigrep sources` and `aigrep sources --json` output is byte-for-byte unchanged (existing snapshots pass untouched)
- [x] `cargo clippy -D warnings` and `cargo test` pass
