# 07: Exclude the calling Session

**What to build:** when an MCP host tells the server which Session is calling it, that Session doesn't show up in its own search results or file lists, so an agent never "recalls" the conversation it's in. The id comes per call from the `tools/call` `_meta` (Codex, opencode, Copilot VS Code) and, failing that, from the environment the server was spawned with (Claude Code, goose, Qwen Code, Copilot CLI). This is best effort and never an error.

See the [MCP server spec](../spec.md) and [ADR 0003](../../../docs/adr/0003-mcp-server-is-a-separate-rust-binary.md). Spec §3 "The calling Session is excluded". Research: [harness-session-env.md](../research/harness-session-env.md).

**Blocked by:** 05

**Status:** ready-for-agent

- [ ] The per-call `_meta` keys and the environment variables in spec §3's table are each recognised and mapped to their Harness code
- [ ] A `_meta` id wins over any environment variable
- [ ] With several environment variables set, the one for the Harness named by `initialize`'s `clientInfo` is used; if none matches, every Session they name is excluded
- [ ] The calling Session is left out of `search_sessions` and `sessions_for_file`, totals included
- [ ] A missing, empty, malformed or unknown id changes nothing and raises no error
- [ ] `read_session` still reads the calling Session when asked by reference
- [ ] Tests: exclusion through `_meta`, through an environment variable, `_meta` winning over the environment, and the calling Session still readable
