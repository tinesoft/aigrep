# 09: npm launcher and distribution

**What to build:** `npx @aigrep/mcp` launches the server on every supported platform, `cargo install aigrep-mcp` works from source, and both release in lockstep with the CLI, first as 1.1.0.

See the [MCP server spec](../spec.md) and [ADR 0003](../../../docs/adr/0003-mcp-server-is-a-separate-rust-binary.md). Spec §1 (`packages/mcp`, platform packages, release), §7 (manual inspection, release smoke).

**Blocked by:** 02

**Status:** ready-for-agent

- [ ] `@aigrep/mcp` package: a bin that launches `aigrep-mcp` through a copy of the CLI package's launcher, with a test that keeps the two copies identical; its "install from source" hint names `cargo install aigrep-mcp`
- [ ] Same `optionalDependencies` on the five platform packages, `engines.node >= 18`, devDependencies on the MCP Inspector and vitest
- [ ] Every platform package ships `aigrep-mcp[.exe]` next to `aigrep[.exe]`; CI, the release workflow and the artifact build script build both bins
- [ ] The npm publish script copies both executables; the npm smoke test runs `npx @aigrep/mcp --version`
- [ ] crates.io publishing includes `aigrep-mcp`, after `aigrep-core`
- [ ] Nx project `mcp-npm` in the existing fixed release group; an `inspect` target opens the Inspector UI on the release binary (`dependsOn` the build, `cache: false`)
- [ ] Commitlint accepts scope `mcp`
- [ ] Locally, the launcher runs the built binary's `--version`
