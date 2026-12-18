# 10: Inspector CLI e2e

**What to build:** the real binary is driven end to end by the MCP Inspector CLI in CI, so a protocol-level regression (bad schema, broken tool, missing prompt) fails the build. This follows watchdog's Inspector e2e.

See the [MCP server spec](../spec.md) and [ADR 0003](../../../docs/adr/0003-mcp-server-is-a-separate-rust-binary.md). Spec §7 "Inspector CLI e2e".

**Blocked by:** 05, 06, 08, 09

**Status:** ready-for-agent

- [ ] Nx target `mcp-npm:e2e`, `dependsOn` the release build of `aigrep-mcp`
- [ ] Writes a temp `mcp.json` running the built binary with `HOME`, `AIGREP_HOME` and `TZ` pointing at the fixture corpus, and runs the Inspector with `MCP_INSPECTOR_SECRET_STORE=memory`
- [ ] `--method tools/list --strict` reports 0 errors
- [ ] A `tools/call` of each of the four tools with `--format json`, checking `structuredContent`
- [ ] `--method prompts/get --prompt-name recall` succeeds
- [ ] Runs in CI on Linux after `cargo build -p aigrep-mcp`
