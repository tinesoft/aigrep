# 09: npm launcher and distribution

**What to build:** `npx @aigrep/mcp` launches the server on every supported platform, `cargo install aigrep-mcp` works from source, and both release in lockstep with the CLI, first as 1.1.0.

See the [MCP server spec](../spec.md) and [ADR 0003](../../../docs/adr/0003-mcp-server-is-a-separate-rust-binary.md). Spec §1 (`packages/mcp`, platform packages, release), §7 (manual inspection, release smoke).

**Blocked by:** 02

**Status:** resolved

- [x] `@aigrep/mcp` package: a bin that launches `aigrep-mcp` through a copy of the CLI package's launcher, with a test that keeps the two copies identical; its "install from source" hint names `cargo install aigrep-mcp`
- [x] Same `optionalDependencies` on the five platform packages, `engines.node >= 18`, devDependencies on the MCP Inspector and vitest
- [x] Every platform package ships `aigrep-mcp[.exe]` next to `aigrep[.exe]`; CI, the release workflow and the artifact build script build both bins
- [x] The npm publish script copies both executables; the npm smoke test runs `npx @aigrep/mcp --version`
- [x] crates.io publishing includes `aigrep-mcp`, after `aigrep-core`
- [x] Nx project `mcp-npm` in the existing fixed release group; an `inspect` target opens the Inspector UI on the release binary (`dependsOn` the build, `cache: false`)
- [x] Commitlint accepts scope `mcp`
- [x] Locally, the launcher runs the built binary's `--version`

## Notes

- `packages/*` are now pnpm workspace members (so `@aigrep/mcp`'s devDependencies install). The
  launchers' `0.0.0` platform `optionalDependencies` are listed in `ignoredOptionalDependencies`.
- `pnpm nx test mcp-npm` (vitest, `packages/mcp/test/launch.test.ts`) checks the two `launch.js`
  copies are identical, runs the built `aigrep-mcp --version` through the launcher from a
  fake npm install, and checks each launcher's `cargo install <name>` hint.
- `mcp-npm:inspect` depends on `mcp-npm:build-server` (a release build of `aigrep-mcp` into
  `dist/target/aigrep-mcp`): an Nx `dependsOn` can't pick `aigrep-mcp:build`'s `production`
  configuration unless `-c production` is passed on the command line.
- The Windows MSI still installs only `aigrep`: an MCP host launches the server itself (npx,
  `cargo install aigrep-mcp` or the release zip), so `aigrep-mcp` has no use on PATH.
- crates.io order needs no change: `aigrep-mcp`'s `nx-release-publish` depends on
  `aigrep-core`'s through `^nx-release-publish`.
