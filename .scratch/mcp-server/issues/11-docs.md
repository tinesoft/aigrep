# 11: Docs

**What to build:** a user can find out how to add aigrep to their MCP host in one copy-paste, and what the server will and won't do.

See the [MCP server spec](../spec.md) and [ADR 0003](../../../docs/adr/0003-mcp-server-is-a-separate-rust-binary.md). Spec §6.

**Blocked by:** 05, 06, 08, 09

**Status:** resolved

- [x] README "Use it from your agent" section with `npx -y @aigrep/mcp` snippets for Claude Code, Codex, Copilot CLI, OpenCode, Claude Desktop, VS Code and Cursor, a generic line for any other MCP host, and `cargo install aigrep-mcp` as the source fallback
- [x] "Planned for v1.1" for the MCP server is gone from the README and the design plan; the TUI's headless block keeps `npx @aigrep/mcp`
- [x] The `aigrep-mcp` crate README covers the four tools, the `recall` prompt, the read-only promise and Redaction

**Notes:** host snippets were checked against each host's docs (December 2026), except Cursor,
whose docs URL now redirects off-site: its `mcpServers` shape is the long-standing one. VS Code is
given its `.mcp.json` / `~/.copilot/mcp-config.json` `mcpServers` form, as `.vscode/mcp.json`
(`servers`) is deprecated; OpenCode's servers sit under `mcp.servers`.
