# The MCP server is a separate Rust binary

aigrep's MCP server is a second binary, `aigrep-mcp`, built from its own crate (`crates/aigrep-mcp`)
on the official Rust SDK (`rmcp`), and it calls `aigrep-core` directly. It ships inside the same
`@aigrep/<platform>` npm packages as `aigrep`, behind a thin `@aigrep/mcp` launcher, so the two
release in lockstep. The Index, the query engine and redaction all live in Rust, and the 50 ms
search budget (ADR 0002) is a Rust property; a server in any other language would only translate
between the MCP host and that core.

## Considered options

- **TypeScript on `@modelcontextprotocol/server`, like `tinesoft/watchdog`'s `@watchdog-sec/mcp`,
  calling `aigrep --json`.** Rejected: it would freeze the CLI's JSON lines into an API, spawn a
  process for every tool call, and need a "read session" CLI command that exists only for it. Its
  real advantages (the newest SDK first, MCP Apps views from `ext-apps`) don't matter while the main
  hosts are terminal harnesses that render no views.
- **TypeScript calling `aigrep-core` through napi bindings.** Rejected: a second native build
  matrix next to the one that already ships the CLI binaries.
- **An `aigrep mcp` subcommand.** Rejected before this ADR (commit `0082ee7`): `aigrep <words>` is a
  search, so `aigrep mcp` must stay a search for "mcp".

## Consequences

`aigrep-mcp` needs tokio (from `rmcp`) while the rest of the workspace stays synchronous; keep tokio
out of `aigrep-core`. Every crate declares the workspace's Rust 1.88, which `rmcp` needs and the
existing dependencies already did. MCP Apps views, when they come, need a JS build
(esbuild) inside `packages/mcp` whose output the Rust binary embeds. The MCP Inspector, an npm tool,
drives the binary's e2e tests from `packages/mcp`.
