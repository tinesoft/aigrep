# @modelcontextprotocol/inspector CLI (verified against 2.20.0)

Research for `.scratch/mcp-server/spec.md` §7, checked on 2026-12-18 by running the Inspector for
real against an rmcp 3.16 probe server and reading its package source. `packages/mcp/e2e/inspector.e2e.ts`
is the working example now. Read this file before you upgrade the Inspector or add an e2e case.

## Version facts

- npm `latest` = **2.20.0**. This is the v2 rewrite. `v1-latest` = 1.0.9. All the flags the spec names exist in v2.
- Bins: `mcp-inspector` (also `inspector`) and `mcpdo`. The mode flag must come **first**: `mcp-inspector --cli …`.
  Modes are `--web` (default), `--cli` and `--tui`.
- `engines.node`: `^22.23.4 || ^24.22.1 || >=26.12.1`. CI uses `node-version: 24`, which resolves to the newest 24.x, so that's fine.
  This container has node 24.20.0, which is *below* that range. It still ran (npm only warns, and pnpm only warns unless
  `engine-strict`). Check pnpm's behaviour: pnpm's default `engineStrict=false` means a warning only.
- Its `postinstall` (`scripts/install-clients.mjs`) is a no-op when installed as a dependency, so pnpm's
  blocked build scripts don't matter (no `onlyBuiltDependencies` entry is needed).
  `@napi-rs/keyring` is a native optional dependency. With `MCP_INSPECTOR_SECRET_STORE=memory` it is not used.

## Config file (`--config`, read-only, never written)

```json
{ "mcpServers": { "aigrep": {
    "command": "/abs/target/release/aigrep-mcp", "args": [],
    "cwd": "/abs/fixture/project",            // supported; sets the server's current dir
    "env": { "HOME": "...", "AIGREP_HOME": "...", "TZ": "UTC" } } } }
```
- **The child gets only a safe env subset plus `env`**: HOME, PATH, SHELL, TERM, USER, PWD. Seen with a parent-only var,
  which was **not** passed on. So HOME/AIGREP_HOME/TZ must sit in `env`. A good side effect: a stray `CLAUDE_CODE_SESSION_ID`
  from the developer's shell does not leak into the e2e server.
- `env` values count as "secrets" (they go to the keychain or `~/.mcp-inspector/secrets.json`). Set
  `MCP_INSPECTOR_SECRET_STORE=memory` (valid values: `keyring|file|memory`). It then prints
  "[mcp-inspector] Secrets are not written anywhere and are lost on exit." to **stderr**.
- An unknown `--server` prints `{"error":{"code":"usage","message":"Server 'nope' not found. Available servers: aigrep"}}` and exits 1.
- `--catalog` (writable, default `~/.mcp-inspector/mcp.json`) is a different thing. Don't use it in tests.

## Commands (all verified)

```sh
export MCP_INSPECTOR_SECRET_STORE=memory
I="mcp-inspector --cli --config $CFG --server aigrep"

$I --method tools/list --strict                 # exit 6 if any error-severity schema problem
$I --method tools/call --tool-name search_sessions --tool-arg text=retry --tool-arg limit=5 --format json
$I --method tools/call --tool-name read_session --tool-args-json '{"session":"cla:…"}' --format json
$I --method tools/call --tool-name echo --tool-arg text=x --tool-metadata threadId=T1 --format json   # sets _meta on tools/call
$I --method prompts/list --format json
$I --method prompts/get --prompt-name recall --prompt-args topic=retry project=. --format json
```

- `--tool-arg k=v` is typed by the inputSchema: string properties keep the raw text, other types are JSON-parsed
  (`limit=5` becomes a number, `harness=["cla"]` an array). `--tool-args-json '{…}'` sends a whole object.
- `--prompt-args k=v …`: values are sent verbatim as strings.
- `--tool-metadata k=v`: `_meta` for tools/call only (verified: the server saw `threadId=T1`).
  `--metadata k=v` applies to every method. Useful for an e2e check of calling-Session exclusion.
- `--format json`: one compact JSON object on stdout, no banners.
  - success: `{"result": <MCP result>}`, e.g. `{"result":{"content":[…],"structuredContent":{…},"isError":false}}`,
    `{"result":{"tools":[…]}}`, `{"result":{"description":"…","messages":[…]}}`
  - failure: `{"error":{"code":"server_error","message":"…","jsonRpcCode":-32602}}`
- `-q/--quiet` drops everything but the payload. Stderr still carries the server's own stderr (the child's stderr is
  passed through) and the secret-store notice. **Parse stdout only.**
- `--strict` prints the full portability report on **stderr** and ends with "`0 errors, N warnings across K tools.`".
  Stdout still carries the tools list (JSON with `--format json`). Without `--strict` the stderr line is
  "Schema portability: 0 errors, 4 warnings across 1 tool. Re-run with --strict for details."
  Warnings seen: a `"type": ["string","null"]` array (schemars' output for `Option<T>`) is a *warning*, and the exit stays 0.
  For "0 errors", assert exit code 0 and/or match `/\b0 errors\b/` on stderr.
- Other useful flags: `--cwd <path>` (stdio cwd), `-e KEY=VALUE` (server env, ad-hoc target mode),
  `--connect-timeout <ms>`, `--protocol-era legacy|auto|modern`, `--output <file>`.

## Exit codes (core/cli/exit-codes.ts)

`0 OK, 1 USAGE, 2 NO_APP, 3 AUTH_REQUIRED, 4 UNREACHABLE, 5 TOOL_ERROR, 6 SCHEMA_UNPORTABLE, 14 SERVER_EXITED, 130 INTERRUPTED`
(plus 7–13 for skills/rate limits).
- A `tools/call` whose result has `isError: true` **exits 5**, and stdout still holds `{"result":{…,"isError":true}}`.
- A JSON-RPC error (e.g. a prompt missing a required arg) also exits 5, with `{"error":{…}}`.
  The e2e test must allow exit 5 for its error-case calls (execa `reject: false`).

## Web UI (`inspect` target)

`mcp-inspector <command> [args…]` (= `--web`) takes the server command as positional args (commander `allowExcessArguments`).
`mcp-inspector dist/target/aigrep-mcp/release/aigrep-mcp` works (the `mcp-npm:inspect` target runs it). The server inherits the safe env (real HOME), so it reads the real `~/.aigrep`.
