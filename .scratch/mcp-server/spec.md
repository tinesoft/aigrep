# Spec: an MCP server for aigrep

Status: resolved

A local stdio MCP server, `npx @aigrep/mcp`, shipped in v1.1. It lets an MCP host (Claude Code, Codex,
Copilot CLI, OpenCode, Claude Desktop, VS Code, Cursor, …) search the Index, read a Session, list the
Sessions that touched a file and see the state of each Harness's Store. It is a second front end to the
same Index as the TUI and the headless CLI, and it is **read-only**. It adds no domain terms: Harness,
Store, Session, Message, Role, Project, Index, Query, Facet, Hit, Relevance, Resume and Redaction keep
their [`GLOSSARY.md`](../../GLOSSARY.md) meaning. "MCP host" is the protocol's word for the program that
launches the server. It is not a domain term, and "agent" stays reserved for the Role.

The architecture decision is [ADR 0003](../../docs/adr/0003-mcp-server-is-a-separate-rust-binary.md).
The model for this spec is `tinesoft/watchdog`'s `@watchdog-sec/mcp`
(`.scratch/mcp-server/spec.md` and `apps/mcp/` in that repo), adapted to a Rust core. Verified notes on
the libraries it builds on: [research/rmcp.md](research/rmcp.md) and
[research/inspector-cli.md](research/inspector-cli.md).

## 1. Workspace layout

- **`crates/aigrep-mcp`**: a new binary crate, bin `aigrep-mcp`, published to crates.io as `aigrep-mcp`
  (`cargo install aigrep-mcp`).
  - Depends on `aigrep-core` (path + version, like `crates/aigrep`), `rmcp` 3.x (`server`, `macros`,
    `transport-io`, `schemars`; dev: `client`), `tokio` (`rt`, `macros`, `io-std`, `sync`, `time`), `serde`,
    `serde_json` and `schemars`.
  - `rust-version.workspace = true`, like every crate: the workspace declares 1.88, which `rmcp` and the
    existing dependencies already need. **tokio never enters `aigrep-core`**: core calls run on
    `spawn_blocking`.
  - Same metadata as `crates/aigrep` (license, repository, authors, keywords with `mcp`).
- **`packages/mcp`, `@aigrep/mcp`**: a thin launcher, just like `packages/aigrep`.
  - `bin/aigrep-mcp.js` calls `launch('aigrep-mcp')`. Share `lib/launch.js` with `packages/aigrep`:
    copy it, and keep the two copies the same with a test. The "install from source" hint names
    `cargo install aigrep-mcp`.
  - Same `optionalDependencies` on the five `@aigrep/<platform>` packages, and `engines.node >= 18`.
  - devDependencies: `@modelcontextprotocol/inspector` (Inspector CLI), `vitest`.
  - Nx project `mcp-npm`, with targets `e2e` and `inspect` (see §7). Commitlint scope `mcp`.
- **Platform packages**: every `@aigrep/<platform>` package ships `bin/aigrep-mcp[.exe]` next to
  `bin/aigrep[.exe]`.
  - Build both bins in `ci.yml`, `release.yml` and `tools/scripts/build-artifacts.sh`
    (`-p aigrep -p aigrep-mcp`).
  - `tools/scripts/npm-publish.mjs` copies both executables, and `npm-smoke.mjs` runs
    `npx @aigrep/mcp --version`.
- **Release**: no new group. The fixed `nx.json` group (`crates/*`, `packages/*`, tag `v{version}`) picks
  up both new projects, so the server releases in lockstep with the CLI, first as **1.1.0**.
  `crates.io` publishing gains `aigrep-mcp`, published after `aigrep-core`.

## 2. Server and data layer

- **CLI surface of the binary**: `aigrep-mcp` serves MCP over stdio. `--version` and `--help` are the
  only flags. Nothing is written to stdout except protocol frames, and logs go to stderr.
- **Factory**: `Server::new(env: Env, clock: impl Clock)` builds the server (`Clock` is a small trait in this crate; core already takes `now` through `search_at`), and `main` hands it to
  `rmcp`'s stdio transport. Every outside dependency (home dirs, `AIGREP_HOME`, the Index location, the
  current directory, "now") goes through `Env` and the clock, so tests can run in-process on the fixture
  corpus.
- **Configuration**: read exactly as the headless CLI does (`crates/aigrep/src/lib.rs` `env()`):
  `~/.aigrep/config.toml`, with `[index] location`, the default `after:` window, whether Subagent
  sessions are included, and case. The server never writes the config.
- **Index refresh**: the headless CLI runs a full incremental rescan per command. The server can't afford
  that, because MCP hosts fire several calls in a row and kill servers often.
  - **Startup**: `initialize` never waits on indexing. Once the transport connects, one incremental
    rescan starts in the background, without being awaited. If it fails, the failure goes to stderr and
    no call fails because of it.
  - **On each tool call**:
    - If a rescan is running, the call waits for it, up to 2 s.
    - If the last rescan finished under **30 s** ago, no rescan.
    - Otherwise the call starts one and waits up to 2 s.
  - **After a wait**: when the wait ends, the call answers from the Index as it stands. If a rescan is
    still running, the result carries `indexing: true` and the text warns "⚠ aigrep is still indexing;
    results may be incomplete." A cold Index (first run) therefore returns partial results instead of
    blocking the MCP host.
  - **One writer**: only one rescan runs per process, and calls read through `Aigrep::reader()`. WAL and
    `busy_timeout` already make reading safe while the TUI or another process writes.
  - **No watcher**: the server runs no file watcher (no `live::Indexer`).
- **Read-only**:
  - No write ever lands in a Store, and the server writes nothing but the Index.
  - It never runs Resume, cd, editor, pane, copy or export.
  - It never calls `Aigrep::reveal`: all text is redacted, as it is in the Index.

## 3. Common tool contract

- **Tools**: four, snake_case, no prefix. All are `readOnlyHint: true`, `destructiveHint: false`,
  `idempotentHint: true` and `openWorldHint: false`.
- **Results**: every result has readable `content` text **and** `structuredContent` that validates
  against the tool's `outputSchema`.
- **Envelope**, on every result: `{ indexedAt, indexing }`.
  - `indexedAt`: when the last rescan finished (RFC 3339), or `null` if none has.
  - `indexing`: whether a rescan is running.
- **Session reference**: a string `"<harness code>:<session id>"`, for example `"cla:3f2a9c1e-…"`. It is
  printed in every result and accepted by `read_session`. A synthetic id (`synthetic_id`) is printed the
  same way and is valid for as long as the Index keeps it.
- **Compact Session**, in every list:
  - `session` (the reference), `harness` (code), `harnessName`;
  - `project` (path or `null`), `orphan`, `title`, `branch`, `models`, `started`, `updated`;
  - `kind` (`session` | `subagent`) and `parent` (reference or `null`);
  - `resume`: the command aigrep would run, as text, or `null` with `resumeOff` giving the reason. For a
    Subagent session, `resume` resumes its parent;
  - `removed`: whether its Harness no longer keeps it (see
    [the removed sessions spec](../removed-sessions/spec.md)). A removed Session has no `resume`, a
    Subagent session included, and neither has a Subagent session whose parent is removed.
- **The calling Session is excluded**: some MCP hosts tell the server which Session is calling it.
  That Session is left out of `search_sessions` and `sessions_for_file` (totals included). The
  research behind this, with every source, is
  [research/harness-session-env.md](research/harness-session-env.md).
  - **Per call, from `_meta`, first.** Some Harnesses send the Session id in the `_meta` of every
    `tools/call`. It is exact and never goes stale, so it wins whenever it is there.
  - **Else from the environment.** Some Harnesses put the Session id in the server's environment when
    they spawn it. The value is fixed at spawn, so it goes stale when the Session changes id while the
    server keeps running (`/clear`, `/resume`, every subagent Session). When several of these variables
    are set (nested Harnesses), use the one belonging to the Harness that `initialize`'s `clientInfo`
    names; if none matches, exclude every Session they name.
  - A missing, empty, malformed or unknown id changes nothing. Exclusion is best effort and is never an
    error.

  | Harness (code) | Source of the Session id |
  |---|---|
  | Codex (`cdx`) | `_meta.threadId` |
  | opencode (`opc`) | `_meta["ai.opencode/sessionID"]` |
  | Copilot VS Code (`cpv`) | `_meta["vscode.conversationId"]` (local chats) |
  | Claude Code (`cla`) | env `CLAUDE_CODE_SESSION_ID` |
  | goose (`gse`) | env `AGENT_SESSION_ID` |
  | Qwen Code (`qwn`) | env `QWEN_CODE_SESSION_ID` (undocumented: inherited from Qwen Code's own environment) |
  | Copilot CLI (`cpc`) | env `COPILOT_AGENT_SESSION_ID` (changelog 1.0.29 only; unverified in current versions) |
  | Kilo Code, Cline, Continue, Vibe, Zed | none |
  | Cursor, Grok Build, Antigravity, Devin, Kiro, Factory Droid | none documented (closed source) |
  | Aider (`aid`) | n/a: no MCP client |

  - `read_session` can still read the calling Session when asked for it by reference.
- **Paths**:
  - `project: "."` and relative `path`s resolve against the server's current directory (MCP hosts launch
    stdio servers in the repo). Absolute paths are taken as given.
  - `~` expands to the home dir.
- **Errors**: invalid arguments return `isError` with a hint for fixing the call:
  - an invalid regex;
  - `before` earlier than `after`;
  - an unknown Harness code (list the valid ones);
  - a malformed or unknown Session reference.

  An Index whose rebuild would drop removed Sessions is refused and left untouched (ADR 0007): every
  tool returns `isError` with a text that asks the user to run `aigrep`. Once they have settled it, the
  next call rescans and answers, with no restart.

  **No error message ever contains transcript text.**
- **Size limits**: on the perf corpus (5k Sessions, `crates/aigrep-core/tests/perf.rs`), every result
  stays under **40,000 characters of text and 150,000 characters in total**. A test checks this for each
  tool at its maximum `limit`.

## 4. Tools

### `search_sessions`

- **Input**: all optional, combined with AND, built into the same `Query` the TUI builds.
  - `text` (free text) and `mode`: `literal` (default) | `regex` | `fuzzy` (| `semantic` since v1.1:
    see [the semantic search spec](../semantic-search/spec.md));
  - `harness: string[]` (codes) and `role: string[]` (`user` | `agent` | `tool` | `shell` | `diff` |
    `code`);
  - `after` and `before` (a duration like `7d`/`12h` or a date, as the CLI's `--after` takes; Date facet
    semantics). With neither, the config's default `after:` window applies, as in the headless CLI;
  - `project` (path, or `"."`), `branch`, `model`;
  - `removed` (boolean): only removed Sessions, or only the others; absent, both (the `removed:` Facet);
  - `sort`: `relevance` (default) | `newest` | `oldest`;
  - `limit` (Sessions; default 10, max 50) and `offset`;
  - `hitsPerSession` (default 3, max 10).
- **No caps**: like a headless query, a search is never capped (ADR 0002). `limit` and the per-hit text
  cap bound the size instead.
- **Output**: `{ …envelope, total, offset, truncated, sessions: [{ …CompactSession, relevance, hitCount,
  hits: [{ msgIdx, role, ts, model, text, ranges }] }] }`.
  - `text` is the Hit's Message cut to 600 characters around the first match, with `…` marking a cut.
    A page's Hits share a **30,000-character** budget: past 50 Hits on a page, each Hit's `text` gets
    an equal share, down to 60 characters, so a full page (50 Sessions × 10 Hits) stays within the size
    limits in §3.
  - `ranges` are character offsets into that cut text.
- **Text**: one block per Session, for example:

  ```
  cla:3f2a… · Claude Code · ~/code/api · ⎇ main · 2026-11-30 · 7 hits
    ▸ "the retry loop keeps hammering the rate limit…"
    resume: claude --resume 3f2a…
  ```

  Each Hit line shows up to 120 characters; the page's Hit lines share 16,000 characters, down to 30
  each. It ends with "N more: call again with offset=…" when `truncated`.

### `read_session`

- **Input**: `session` (reference, required), `offset` (Message index, default 0), `limit` (default 50,
  max 200), `role: string[]` (optional filter).
- **Output**: `{ …envelope, session: CompactSession, messageCount, offset, truncated, messages: [{ msgIdx,
  role, ts, model, text, truncated }] }`.
  - Each Message's `text` is capped at **4,000 characters**, with `truncated: true` when cut.
  - Besides `limit`, a page ends before **25,000 characters** of Message text (its first Message always
    fits), so a page at `limit: 200` stays within the size limits in §3.
  - `msgIdx` is the same index `search_sessions` gives in its Hits, so an agent can read around a Hit with
    `offset: msgIdx - k`.
- **Text**: a header with the Session's Harness, Project, branch, dates and `resume`. Then one block per
  Message, headed by its Role glyph (`▸ ◇ ⚙ $ ± ‹›`) and time. It ends with "Messages N–M of T; call again
  with offset=…" when `truncated`.

### `sessions_for_file`

- **Input**: `path` (required), `limit` (default 20, max 100), `offset`.
- **Output**: `{ …envelope, path, total, offset, truncated, sessions: CompactSession[] }`, newest first
  (`Aigrep::sessions_touching`, as `aigrep --file`). `path` comes back resolved.
- **Text**: one line per Session, then the "N more" footer.

### `list_sources`

- **Input**: none.
- **Output**: `{ …envelope, sources: [{ harness, harnessName, family, support (full | partial |
  experimental), found, stores: [path], sessions, size, lastIndexed, warnings: [{ kind, text }] }] }`.
  Same data as `aigrep sources --json`.
- **Text**: the same table `aigrep sources` prints.

### Prompt `recall`

- **Arguments**: `topic` (required) and `project` (optional; `"."` for the current Project).
- **It tells the agent to**:
  1. Call `search_sessions` with `text: topic` (and `project` when given), trying `mode: fuzzy` if the
     literal search finds nothing.
  2. Call `read_session` on the top 1–3 Sessions, around their Hits.
  3. Summarise what was tried and what was decided, citing each Session's reference and date.
  4. Give each Session's `resume` command for the user to run. Never run it itself.

## 5. Out of scope (for this spec)

- **MCP Apps views** (a Reader card, a Results list in the TUI's colour tokens): deferred to a later
  minor version, because the main MCP hosts are terminal Harnesses that render no views. ADR 0003 notes
  what they will need.
- **Semantic search**: out of scope here; the server gained `mode: semantic` in v1.1, specified in
  [the semantic search spec](../semantic-search/spec.md) (issue 09).
- **`list_projects`**: Facets on `search_sessions` already cover the need.
- **Revealing redacted text, running Resume or any exit action, writing to Stores.**
- **A remote (HTTP) transport or a hosted endpoint.**
- **One-click installers** (an MCPB bundle, a Claude Code plugin or marketplace entry): a follow-up once
  the npm package is proven.

## 6. Documentation

- **README**: a "Use it from your agent" section with `npx -y @aigrep/mcp` setup snippets for:
  - Claude Code (`claude mcp add aigrep -- npx -y @aigrep/mcp`);
  - Codex (`~/.codex/config.toml`);
  - Copilot CLI, OpenCode, Claude Desktop, VS Code and Cursor (their JSON);
  - a generic line for any other MCP host.

  Also `cargo install aigrep-mcp` as the source fallback.
- **Update existing docs**: drop "planned for v1.1" for the MCP server in `README.md` and
  `docs/design/plan.md`. The TUI's headless block keeps `npx @aigrep/mcp`.
- **`crates/aigrep-mcp/README.md`**: the tools, the prompt, the read-only promise and Redaction.

## 7. Testing

- **In-process integration** (`crates/aigrep-mcp/tests/`): build `Server::new` on the fixture corpus
  (`crates/aigrep-core/tests/fixtures/*/home`, with `AIGREP_HOME` in a tempdir and `TZ=UTC`, as
  `crates/aigrep/tests/cli.rs` does), connect an `rmcp` client over an in-memory duplex, and cover:
  - `tools/list`: four tools, each with an input and output schema;
  - each tool's `structuredContent` against its schema, and its text (insta snapshots);
  - paging and `truncated` for every list;
  - every error case in §3, checking that no transcript text leaks into the error;
  - the 4,000-character Message cap and the 600-character Hit cut;
  - Redaction: a fixture secret never shows up in any tool's output;
  - exclusion of the calling Session, through `_meta`, through its env var, and `_meta` winning over the env var;
  - the refresh rules: no rescan under 30 s, a call waiting for a running rescan, `indexing: true` on a
    cold Index (using an injected clock and a slow adapter);
  - the read-only guard: the fixture Stores are unchanged after every tool runs (reuse
    `crates/aigrep-core/tests/read_only.rs`'s approach);
  - the size limits from §3 on the perf corpus.
- **Inspector CLI e2e** (`packages/mcp/e2e/inspector.e2e.ts`, Nx target `mcp-npm:e2e`, `dependsOn` the
  release build of `aigrep-mcp`). This follows watchdog's `apps/mcp/e2e/inspector.e2e.ts`.
  - Write a temp `mcp.json` that runs the built binary with `HOME`, `AIGREP_HOME` and `TZ` pointing at
    the fixture corpus.
  - Run `mcp-inspector --cli --config … --server aigrep` with `MCP_INSPECTOR_SECRET_STORE=memory`.
  - Cover:
    - `--method tools/list --strict` (0 errors);
    - a `tools/call` of each tool with `--format json`, checking `structuredContent`;
    - `--method prompts/get --prompt-name recall`.
  - Runs in CI on Linux after `cargo build -p aigrep-mcp`.
- **Manual inspection**: Nx target `mcp-npm:inspect`, running `mcp-inspector <target>/release/aigrep-mcp`,
  with `dependsOn` the build and `cache: false`. It opens the Inspector UI against the real `~/.aigrep`.
- **Release smoke**: `npm-smoke.mjs` runs `npx @aigrep/mcp --version` against the published packages.
- **Quality bar**: `cargo clippy -D warnings` and `cargo test` cover the new crate.

## Comments
