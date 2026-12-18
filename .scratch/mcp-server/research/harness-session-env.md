# Which Harnesses tell a stdio MCP server the calling Session's id?

Research for `.scratch/mcp-server/spec.md` §3, "The calling Session is excluded". Checked on 2026-12-18
against the sources linked below. Vocabulary follows `GLOSSARY.md`: Harness, Session, Store.

## Answer

Of the 19 Harnesses aigrep has adapters for, 18 can launch stdio MCP servers. Aider is the exception: it
has no MCP client. Four Harnesses put the calling Session's id in the server's process environment:

- **Claude Code** sets `CLAUDE_CODE_SESSION_ID`. It is documented.
- **Copilot CLI** sets `COPILOT_AGENT_SESSION_ID`. It is in the vendor changelog for 1.0.29.
- **goose** sets `AGENT_SESSION_ID`. It is in the source and the docs.
- **Qwen Code** sets `QWEN_CODE_SESSION_ID`. Nothing documents this: the variable reaches the server only
  because Qwen Code writes it into its own `process.env`, and stdio servers inherit `process.env`.

In all four the value is the id aigrep's adapter indexes for that Harness, so
`<harness code>:<env value>` names a Session in the index. For Copilot CLI this match is unverified at
the value level (see its notes). All four values are fixed when the server is **spawned**. A Session
that changes id while the server keeps running is missed: `/clear`, `/new` or `/resume` in Claude Code
and Qwen Code (Copilot CLI and goose unverified), and every subagent Session. Exclusion is
therefore best effort, which the spec already allows.

The other 14 Harnesses that can launch stdio MCP servers pass no Session id in the environment. Of these:

- Codex, opencode and VS Code (Copilot VS Code) send the id at the **MCP protocol level** instead, in
  the `_meta` of each `tools/call`. These are open source, so the absence of an environment variable
  is checked in their code.
- Cursor, Antigravity, Grok Build, Devin, Kiro and Factory Droid are closed source. Their docs name
  no such variable. Treat "none" for them as **unverified** beyond the docs.

## Table

"Matches" means the value equals `SessionKey.id` as aigrep's adapter builds it, so
`<code>:<value>` names an indexed Session.

| Harness (code) | Variable in stdio MCP server env | Matches indexed Session id? | Citation |
|---|---|---|---|
| Claude Code (`cla`) | `CLAUDE_CODE_SESSION_ID` | Yes: the transcript file stem. The value is the id at spawn. | [env-vars doc](https://code.claude.com/docs/en/env-vars) (`CLAUDE_CODE_SESSION_ID` row) |
| Codex CLI (`cdx`) | none (`_meta.threadId` on `tools/call`, protocol-level) | `_meta.threadId` matches (`session_meta.id`) | [utils.rs#L16-L58](https://github.com/openai/codex/blob/f5a2ea15a858a37d3c31a9430cebd580b4164969/codex-rs/rmcp-client/src/utils.rs#L16-L58), [mcp_tool_call.rs#L732-L737](https://github.com/openai/codex/blob/f5a2ea15a858a37d3c31a9430cebd580b4164969/codex-rs/core/src/mcp_tool_call.rs#L732-L737) |
| Antigravity (`agy`) | none documented (**unverified**, closed source) | n/a | [MCP doc](https://antigravity.google/docs/mcp.md), [hooks doc](https://antigravity.google/docs/hooks.md) |
| Copilot CLI (`cpc`) | `COPILOT_AGENT_SESSION_ID` (since 1.0.29) | Probably. The name says Session id, but the match is **unverified** at the value level (closed source). | [changelog.md#L5163](https://github.com/github/copilot-cli/blob/49a60cb4d6059c23a7b1d78e3a436dda4abc21b3/changelog.md#L5163) |
| Copilot VS Code (`cpv`) | none (`_meta["vscode.conversationId"]`, protocol-level) | `vscode.conversationId` matches for local chat sessions | [extHostMcpNode.ts#L81-L98](https://github.com/microsoft/vscode/blob/0ca9a840038e2bf4805f87f38b7dcf47fe2f4147/src/vs/workbench/api/node/extHostMcpNode.ts#L81-L98), [mcpServer.ts#L1342-L1347](https://github.com/microsoft/vscode/blob/0ca9a840038e2bf4805f87f38b7dcf47fe2f4147/src/vs/workbench/contrib/mcp/common/mcpServer.ts#L1342-L1347) |
| Grok Build (`grk`) | none documented (**unverified**, 2.x closed source) | n/a | [settings reference, `[mcp_servers.<name>]`](https://docs.grok.com/build/settings/reference) |
| Vibe (`vib`) | none | n/a | [registry.py#L476-L489](https://github.com/mistralai/mistral-vibe/blob/c3b1461b22133d2b6154b2ad0c54ca74c6c6320b/vibe/core/tools/mcp/registry.py#L476-L489), [stdio_defaults.py#L47-L68](https://github.com/mistralai/mistral-vibe/blob/c3b1461b22133d2b6154b2ad0c54ca74c6c6320b/vibe/core/tools/mcp/stdio_defaults.py#L47-L68) |
| Cursor (`cur`) | none documented (**unverified**, closed source) | n/a | [MCP doc](https://cursor.com/docs/mcp.md), [hooks doc, Environment variables](https://cursor.com/docs/hooks.md) |
| Devin (`dvn`) | none documented (**unverified**, closed source) | n/a | [MCP configuration](https://docs.devin.ai/cli/extensibility/mcp/configuration.md), [hooks overview](https://docs.devin.ai/cli/extensibility/hooks/overview.md) |
| Kiro (`kir`) | none documented (**unverified**, closed source) | n/a | [MCP doc](https://kiro.dev/docs/mcp.md), [hooks doc](https://kiro.dev/docs/hooks.md) |
| Zed (`zed`) | none | n/a | [stdio_transport.rs#L39](https://github.com/zed-industries/zed/blob/82c2690b36cd26636791e73126b94597a82556b4/crates/context_server/src/transport/stdio_transport.rs#L39) |
| opencode (`opc`) | none (`_meta["ai.opencode/sessionID"]`, protocol-level) | `ai.opencode/sessionID` matches (`session.id`) | [client.ts#L582-L590](https://github.com/anomalyco/opencode/blob/ea1d0b186973887baede40756d9fb5138d93b05b/packages/core/src/mcp/client.ts#L582-L590), [client.ts#L983](https://github.com/anomalyco/opencode/blob/ea1d0b186973887baede40756d9fb5138d93b05b/packages/core/src/mcp/client.ts#L983) |
| Aider (`aid`) | n/a: no MCP client | n/a | [Aider-AI/aider @5dc9490](https://github.com/Aider-AI/aider/tree/5dc9490bb35f9729ef2c95d00a19ccd30c26339c) (no MCP code) |
| Cline (`cln`) | none | n/a | [McpHub.ts#L487-L495](https://github.com/cline/cline/blob/9989d14323e87ca176c90916100e9437751b9129/apps/vscode/src/services/mcp/McpHub.ts#L487-L495), [sdk client.ts#L468-L475](https://github.com/cline/cline/blob/9989d14323e87ca176c90916100e9437751b9129/sdk/packages/core/src/extensions/mcp/client.ts#L468-L475) |
| Factory Droid (`fdr`) | none documented (**unverified**, closed source) | n/a | [MCP doc](https://docs.factory.ai/cli/configuration/mcp.md), [hooks reference, Environment variables](https://docs.factory.ai/reference/hooks-reference.md) |
| Qwen Code (`qwn`) | `QWEN_CODE_SESSION_ID`, inherited from `process.env` | Yes: the records' `sessionId`. The value is the id at spawn. | [config.ts#L3305-L3314](https://github.com/QwenLM/qwen-code/blob/29d40d89c2ecfb976c7d5671ff0105029c6e4f26/packages/core/src/config/config.ts#L3305-L3314), [mcp-client.ts#L3292-L3306](https://github.com/QwenLM/qwen-code/blob/29d40d89c2ecfb976c7d5671ff0105029c6e4f26/packages/core/src/tools/mcp-client.ts#L3292-L3306) |
| Kilo Code (`kil`) | none | n/a | [mcp/index.ts#L468-L478](https://github.com/Kilo-Org/kilocode/blob/6b4c9e70be7fbe47ea987488cc317a61efe98b2f/packages/opencode/src/mcp/index.ts#L468-L478) |
| goose (`gse`) | `AGENT_SESSION_ID` | Yes: `sessions.id`, e.g. `20260217_5` | [oi-kit-agent mcp/mod.rs#L741-L751](https://github.com/aaif-goose/goose/blob/d7dcf763dfddd8e2fe123320fcee593c555406e6/crates/oi-kit-agent/src/mcp/mod.rs#L741-L751), [environment-variables.md#L570](https://github.com/aaif-goose/goose/blob/d7dcf763dfddd8e2fe123320fcee593c555406e6/documentation/docs/guides/environment-variables.md#L570) |
| Continue (`cnt`) | none (see the note on a test variable that can leak) | n/a | [MCPConnection.ts#L556-L602](https://github.com/continuedev/continue/blob/5522c6f44ca0ac3528b37244818fbfa39b5af470/core/context/mcp/MCPConnection.ts#L556-L602), [mcpTransports.ts#L73-L90](https://github.com/continuedev/continue/blob/5522c6f44ca0ac3528b37244818fbfa39b5af470/extensions/cli/src/services/mcpTransports.ts#L73-L90) |

## Per-Harness notes

The list of Harnesses comes from `REGISTRY` in `crates/aigrep-core/src/adapters/mod.rs` and `HarnessId` in
`crates/aigrep-core/src/model.rs`.

### Claude Code (`cla`): `CLAUDE_CODE_SESSION_ID`

- **The variable.** The [env-vars doc](https://code.claude.com/docs/en/env-vars) (`CLAUDE_CODE_SESSION_ID`
  row) says it is "Set automatically to the current session ID in Bash and PowerShell tool subprocesses,
  hook command subprocesses, and stdio MCP server subprocesses."
- **It is fixed at spawn.** The same row says "An MCP server subprocess retains the ID it was spawned
  with. On `--resume <session-id>` it receives the resumed ID … On `--continue` or `--resume` without an
  explicit ID it may receive the initial startup ID instead." So after `/clear`, or after `--continue`,
  the server can carry a different Session's id than the one calling it.
- **It matches the index.** The adapter keys a main Session by its transcript file stem (`claude_code.rs`,
  `SessionKey { id: stem }`). That file stem is the session id.
- **Subagents.** A subagent transcript is its own Session, keyed by the agent file's stem. An MCP server
  spawned for the main session carries the parent's id, so a subagent's call would exclude its parent,
  not itself.
- **`CLAUDE_CODE_MCP_ALLOWLIST_ENV=1`.** This setting spawns stdio servers with "only a safe baseline
  environment plus the server's configured `env`". Whether `CLAUDE_CODE_SESSION_ID` is in that baseline
  is **unverified**.
- **Adjacent mechanisms:**
  - `CLAUDE_CODE_CHILD_SESSION` is "Not set for stdio MCP server subprocesses". It is a flag and carries
    no id.
  - `CLAUDE_CODE_BRIDGE_SESSION_ID` and `CLAUDE_CODE_REMOTE_SESSION_ID` are set only in Bash and hook
    subprocesses (Remote Control), or only in cloud sessions. The doc does not list stdio MCP servers for
    either. Their values are `session_…` ids, not transcript ids.
  - Whether Claude Code puts a session id in a `tools/call` `_meta` is **unverified**.

### Codex CLI (`cdx`): no variable; `_meta.threadId` at the protocol level

- **The environment is an allowlist.** A local stdio server's environment is built by
  `create_env_for_mcp_server`
  ([utils.rs#L16-L58](https://github.com/openai/codex/blob/f5a2ea15a858a37d3c31a9430cebd580b4164969/codex-rs/rmcp-client/src/utils.rs#L16-L58)),
  which [stdio_server_launcher.rs#L479](https://github.com/openai/codex/blob/f5a2ea15a858a37d3c31a9430cebd580b4164969/codex-rs/rmcp-client/src/stdio_server_launcher.rs#L479)
  calls. It contains only:
  - the allowlist `DEFAULT_ENV_VARS`: `HOME`, `LOGNAME`, `PATH`, `SHELL`, `USER`, `LANG`, `LC_ALL`, `TERM`,
    `TMPDIR`, `TZ` ([#L163-L175](https://github.com/openai/codex/blob/f5a2ea15a858a37d3c31a9430cebd580b4164969/codex-rs/rmcp-client/src/utils.rs#L163-L175));
  - CA-bundle variables;
  - the server's configured `env` and `env_vars`.

  No session or thread id is added.
- **Adjacent: shell commands only.** `CODEX_THREAD_ID` and `CODEX_SESSION_ID`
  ([shell_environment.rs#L6-L7](https://github.com/openai/codex/blob/f5a2ea15a858a37d3c31a9430cebd580b4164969/codex-rs/protocol/src/shell_environment.rs#L6-L7))
  are injected into shell and exec tool environments:
  [shell_environment.rs#L174](https://github.com/openai/codex/blob/f5a2ea15a858a37d3c31a9430cebd580b4164969/codex-rs/protocol/src/shell_environment.rs#L174)
  and [core/src/exec_env.rs#L41-L42](https://github.com/openai/codex/blob/f5a2ea15a858a37d3c31a9430cebd580b4164969/codex-rs/core/src/exec_env.rs#L41-L42).
  They do **not** reach MCP servers.
- **Protocol level: the id does reach the server here.** On every MCP `tools/call`, Codex adds
  `_meta.threadId` and `_meta.sessionId` (`with_mcp_tool_call_ids_meta`,
  [mcp_tool_call.rs#L732-L737](https://github.com/openai/codex/blob/f5a2ea15a858a37d3c31a9430cebd580b4164969/codex-rs/core/src/mcp_tool_call.rs#L732-L737)
  and [#L1743-L1775](https://github.com/openai/codex/blob/f5a2ea15a858a37d3c31a9430cebd580b4164969/codex-rs/core/src/mcp_tool_call.rs#L1743-L1775)).
  - `threadId` is the thread's own id. The adapter keys a Session by `session_meta.id`, which is a
    `ThreadId` (`codex.rs` `key(&id)`; `SessionMeta.id` in
    [protocol.rs#L3648-L3661](https://github.com/openai/codex/blob/f5a2ea15a858a37d3c31a9430cebd580b4164969/codex-rs/protocol/src/protocol.rs#L3648-L3661)).
    So **`_meta.threadId` matches**, subagent threads included.
  - `_meta.sessionId` is the id of the root thread ("session_id is equal to the root thread's ID"). It
    matches only for a root thread.

### Copilot CLI (`cpc`): `COPILOT_AGENT_SESSION_ID`

- **The variable.** The vendor changelog for 1.0.29 (2026-04-16) says "Shell commands and MCP servers now
  receive COPILOT_AGENT_SESSION_ID as an environment variable"
  ([changelog.md#L5163](https://github.com/github/copilot-cli/blob/49a60cb4d6059c23a7b1d78e3a436dda4abc21b3/changelog.md#L5163)).
- **Not documented elsewhere.** The variable is not on the
  [CLI command reference](https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-command-reference).
- **Could not check the code.** The CLI is closed source. The shipped linux-arm64 binary of 1.0.129 does
  not expose its JS as plain strings, and running it was not attempted. So it is **unverified** that
  the variable is still set in current versions, and what happens to it after `/clear`, `/new` or
  `/resume`.
- **The match is probable, not verified.** The adapter keys a Session by `sessionId` from the
  `session.start` event, falling back to `workspace.yaml` `id` (`copilot_cli.rs`). That is the session's
  id, so the variable most likely carries the same value, but this is **unverified** at the value level.
- **Adjacent: hooks.** The changelog says hooks get `session_id` in their JSON payload
  ([#L5278](https://github.com/github/copilot-cli/blob/49a60cb4d6059c23a7b1d78e3a436dda4abc21b3/changelog.md#L5278)).

### Copilot VS Code (`cpv`): no variable; `_meta["vscode.conversationId"]`

- **The environment.** VS Code spawns stdio servers from the extension host with `{ ...process.env }`,
  plus `envFile` and the configured `env`
  ([extHostMcpNode.ts#L81-L98](https://github.com/microsoft/vscode/blob/0ca9a840038e2bf4805f87f38b7dcf47fe2f4147/src/vs/workbench/api/node/extHostMcpNode.ts#L81-L98)).
  It adds no chat session id. The servers are shared across chats, so there is no single caller at
  spawn time.
- **Protocol level.** On a tool call made from a chat, VS Code sets
  `_meta["vscode.conversationId"] = chatSessionResourceToId(resource)` and `_meta["vscode.requestId"]`
  ([mcpServer.ts#L1342-L1347](https://github.com/microsoft/vscode/blob/0ca9a840038e2bf4805f87f38b7dcf47fe2f4147/src/vs/workbench/contrib/mcp/common/mcpServer.ts#L1342-L1347)).
  - For a local chat session, `chatSessionResourceToId` returns the bare session id
    ([chatUri.ts#L67-L75](https://github.com/microsoft/vscode/blob/0ca9a840038e2bf4805f87f38b7dcf47fe2f4147/src/vs/workbench/contrib/chat/common/model/chatUri.ts#L67-L75)).
    The adapter keys a Session by `sessionId` in the session file, falling back to the file stem
    (`copilot_vscode.rs` L160-L161), so for local sessions **this matches**.
  - For other session types the value is a URI string, and it does not match.

### opencode (`opc`): no variable; `_meta["ai.opencode/sessionID"]`

- **The environment.** A local server is spawned with only `BUN_BE_BUN` (when the command is `opencode`)
  and the configured `environment`, merged over the host environment by the spawner (`extendEnv: true`).
  See [client.ts#L582-L590](https://github.com/anomalyco/opencode/blob/ea1d0b186973887baede40756d9fb5138d93b05b/packages/core/src/mcp/client.ts#L582-L590)
  and [stdio.ts#L26-L35](https://github.com/anomalyco/opencode/blob/ea1d0b186973887baede40756d9fb5138d93b05b/packages/core/src/mcp/stdio.ts#L26-L35).
  MCP connections are pooled per instance, not per Session.
  (Repo: `sst/opencode` now redirects to `anomalyco/opencode`.)
- **Protocol level.** `callTool` sends `_meta: { "ai.opencode/sessionID": sessionID }`
  ([client.ts#L983](https://github.com/anomalyco/opencode/blob/ea1d0b186973887baede40756d9fb5138d93b05b/packages/core/src/mcp/client.ts#L983)).
  The MCP tool wrapper passes `context.sessionID`
  ([tool/mcp.ts#L117](https://github.com/anomalyco/opencode/blob/ea1d0b186973887baede40756d9fb5138d93b05b/packages/core/src/tool/mcp.ts#L117)).
  That is the `session.id` (`ses_…`) the adapter reads (`formats/opencode_db.rs`), so **it matches**.
- **Adjacent: shell tool only.** The shell tool sets `OPENCODE_SESSION_ID`
  ([tool/plugin/shell.ts#L676](https://github.com/anomalyco/opencode/blob/ea1d0b186973887baede40756d9fb5138d93b05b/packages/core/src/tool/plugin/shell.ts#L676)).
  It does not reach MCP servers.

### Kilo Code (`kil`): none

- **The environment.** The current CLI is an opencode fork. It spawns local servers with
  `StdioClientTransport`, passing `env: modelEnv({ ...mcp.environment })`
  ([mcp/index.ts#L468-L478](https://github.com/Kilo-Org/kilocode/blob/6b4c9e70be7fbe47ea987488cc317a61efe98b2f/packages/opencode/src/mcp/index.ts#L468-L478)).
  `modelEnv` is `process.env` minus Kilo credentials
  ([kilocode/process/env.ts](https://github.com/Kilo-Org/kilocode/blob/6b4c9e70be7fbe47ea987488cc317a61efe98b2f/packages/opencode/src/kilocode/process/env.ts)).
- **No protocol-level id.** No `_meta` session id is sent from `mcp/index.ts`.
- **`KILO_SESSION_ID` is read, not set.** It is only *read* by `kilo pr`
  ([cli/cmd/pr.ts#L167-L176](https://github.com/Kilo-Org/kilocode/blob/6b4c9e70be7fbe47ea987488cc317a61efe98b2f/packages/opencode/src/cli/cmd/pr.ts#L167-L176)).
- **The legacy store.** The legacy Cline-fork extension (the adapter's `legacy` store) is archived.

### goose (`gse`): `AGENT_SESSION_ID`

- **The variable.** When a stdio extension is started for a session, goose inserts
  `AGENT_SESSION_ID = session_id` into the extension's environment
  ([oi-kit-agent/src/mcp/mod.rs#L741-L751](https://github.com/aaif-goose/goose/blob/d7dcf763dfddd8e2fe123320fcee593c555406e6/crates/oi-kit-agent/src/mcp/mod.rs#L741-L751)).
  An extension started without a session gets no variable.
- **Documented.** [environment-variables.md#L570](https://github.com/aaif-goose/goose/blob/d7dcf763dfddd8e2fe123320fcee593c555406e6/documentation/docs/guides/environment-variables.md#L570)
  and [#L629](https://github.com/aaif-goose/goose/blob/d7dcf763dfddd8e2fe123320fcee593c555406e6/documentation/docs/guides/environment-variables.md#L629)
  say: "automatically available to STDIO extensions and the Developer extension shell commands", with
  the example value `20260217_5`.
  (Repo: `block/goose` now redirects to `aaif-goose/goose`.)
- **It matches the index.** The adapter keys a Session by `sessions.id` in `sessions.db`, or by the stem of
  a legacy `.jsonl` file (`goose.rs`). That is the same id.
- **Adjacent: the Developer shell** also sets `AGENT_SESSION_ID`
  ([developer/shell.rs#L714](https://github.com/aaif-goose/goose/blob/d7dcf763dfddd8e2fe123320fcee593c555406e6/crates/goose/src/agents/platform_extensions/developer/shell.rs#L714)).

### Qwen Code (`qwn`): `QWEN_CODE_SESSION_ID`, inherited

- **How the variable gets set.** The first `Config` in the process writes
  `process.env['QWEN_CODE_SESSION_ID'] = this.sessionId` in its constructor
  ([config.ts#L3305-L3314](https://github.com/QwenLM/qwen-code/blob/29d40d89c2ecfb976c7d5671ff0105029c6e4f26/packages/core/src/config/config.ts#L3305-L3314)).
  It rewrites the variable on `startNewSession` (`/clear`, `/resume`), outside daemon contexts
  ([#L6401-L6410](https://github.com/QwenLM/qwen-code/blob/29d40d89c2ecfb976c7d5671ff0105029c6e4f26/packages/core/src/config/config.ts#L6401-L6410)).
- **How it reaches the server.** Stdio MCP servers get `sanitizeChildEnv(process.env)` plus the configured
  `env` ([mcp-client.ts#L3292-L3306](https://github.com/QwenLM/qwen-code/blob/29d40d89c2ecfb976c7d5671ff0105029c6e4f26/packages/core/src/tools/mcp-client.ts#L3292-L3306)).
  The sanitizer strips only the tokens listed in `INTERNAL_SECRET_ENV_VARS`
  ([sanitize-child-env.ts#L38-L44](https://github.com/QwenLM/qwen-code/blob/29d40d89c2ecfb976c7d5671ff0105029c6e4f26/packages/core/src/utils/sanitize-child-env.ts#L38-L44)),
  so the session id passes through. MCP discovery runs in `Config.initialize()`, after the constructor.
- **This is inheritance, not a contract.** No doc lists it for MCP servers. A server spawned before
  `/clear` keeps the old id. In daemon mode (`qwen serve`), one process hosts many Sessions, and the
  variable holds the first one's id.
- **It matches the index.** The adapter keys a Session by the chat records' `sessionId`, falling back to
  the file stem (`qwen_code.rs`). Recording writes `config.getSessionId()`.

### Continue (`cnt`): none

- **The IDE extension (core)** passes only a fixed list of common variables, `PATH`, and the configured
  `env` ([MCPConnection.ts#L556-L602](https://github.com/continuedev/continue/blob/5522c6f44ca0ac3528b37244818fbfa39b5af470/core/context/mcp/MCPConnection.ts#L556-L602)).
- **The `cn` CLI** passes the configured `env` plus all of `process.env`
  ([mcpTransports.ts#L73-L90](https://github.com/continuedev/continue/blob/5522c6f44ca0ac3528b37244818fbfa39b5af470/extensions/cli/src/services/mcpTransports.ts#L73-L90)).
- **A test variable that can leak (not a contract).** `cn` keeps a test-only `CONTINUE_CLI_TEST_SESSION_ID`
  in `process.env` when the user picks a session in `cn ls` or the TUI session picker
  ([session.ts#L96](https://github.com/continuedev/continue/blob/5522c6f44ca0ac3528b37244818fbfa39b5af470/extensions/cli/src/session.ts#L96),
  [commands/ls.ts#L20](https://github.com/continuedev/continue/blob/5522c6f44ca0ac3528b37244818fbfa39b5af470/extensions/cli/src/commands/ls.ts#L20)).
  A stdio server spawned after that would inherit it. This is incidental, so do not rely on it.
- **The repo is stale.** Its last commit is 2026-07-20.

### Cline (`cln`): none

- **The VS Code extension** passes `getDefaultEnvironment()` plus the configured `env`
  ([McpHub.ts#L487-L495](https://github.com/cline/cline/blob/9989d14323e87ca176c90916100e9437751b9129/apps/vscode/src/services/mcp/McpHub.ts#L487-L495)).
- **The SDK and CLI runtime** pass `process.env` plus the configured `env`
  ([sdk client.ts#L468-L475](https://github.com/cline/cline/blob/9989d14323e87ca176c90916100e9437751b9129/sdk/packages/core/src/extensions/mcp/client.ts#L468-L475)).
- **No protocol-level id.** No session id goes in `_meta` either.

### Vibe (`vib`): none

- **The environment.** Stdio servers get the MCP Python SDK's `DEFAULT_INHERITED_ENV_VARS` allowlist plus
  the configured `env`
  ([registry.py#L476-L489](https://github.com/mistralai/mistral-vibe/blob/c3b1461b22133d2b6154b2ad0c54ca74c6c6320b/vibe/core/tools/mcp/registry.py#L476-L489),
  [stdio_defaults.py#L47-L68](https://github.com/mistralai/mistral-vibe/blob/c3b1461b22133d2b6154b2ad0c54ca74c6c6320b/vibe/core/tools/mcp/stdio_defaults.py#L47-L68)).
- **Adjacent: shell commands only.** They get `VIBE_SESSION=1`
  ([utils/shell.py#L12](https://github.com/mistralai/mistral-vibe/blob/c3b1461b22133d2b6154b2ad0c54ca74c6c6320b/vibe/core/utils/shell.py#L12)),
  which is a flag, not an id.

### Zed (`zed`): none

- **The environment.** A context server is spawned with the inherited environment plus `binary.env`
  ([stdio_transport.rs#L39](https://github.com/zed-industries/zed/blob/82c2690b36cd26636791e73126b94597a82556b4/crates/context_server/src/transport/stdio_transport.rs#L39)).
  Context servers are project-scoped and shared by threads.
- **No protocol-level id.** Tool calls send `meta: None`
  ([context_server_registry.rs#L368-L372](https://github.com/zed-industries/zed/blob/82c2690b36cd26636791e73126b94597a82556b4/crates/agent/src/tools/context_server_registry.rs#L368-L372)).

### Aider (`aid`): no MCP

The repo at [5dc9490](https://github.com/Aider-AI/aider/tree/5dc9490bb35f9729ef2c95d00a19ccd30c26339c) has no
MCP client code. The only match for "mcp" is a comment about a pywin32 dependency in
`requirements/requirements.in`.

### Cursor (`cur`): none documented (unverified)

- **MCP doc.** The [MCP doc](https://cursor.com/docs/mcp.md) covers `env`, `envFile` and `${env:NAME}`
  interpolation only.
- **Adjacent: hooks.** The [hooks doc](https://cursor.com/docs/hooks.md) "Environment variables" section
  lists `CURSOR_PROJECT_DIR`, `CURSOR_TRANSCRIPT_PATH` and others, **for hook scripts only**. Hooks get
  `conversation_id` and `session_id` in their stdin JSON. Variables returned by a `sessionStart` hook
  apply to "subsequent hook executions", not to MCP servers.
- **Closed source,** so "none" is **unverified** beyond the docs.

### Grok Build (`grk`): none documented (unverified)

- **MCP config.** The TUI's [settings reference, `[mcp_servers.<name>]`](https://docs.grok.com/build/settings/reference)
  says `${VAR}` expansion applies to `url`, `command`, `args`, `env` and `headers`, and "Headers may also
  use `{{session_id}}`". So the Session id is available only as a header template for **remote (HTTP)
  servers**, an adjacent mechanism that does not reach stdio servers. Whether `{{session_id}}` expands
  in `env` is **unverified**, and the doc implies it does not.
- **Adjacent: hooks.** Hooks get `GROK_SESSION_ID`
  ([Terminal UI hooks, "The script contract"](https://docs.grok.com/build/features/hooks)), for hooks
  only.
- **Closed source.** 2.x is closed source.

### Antigravity (`agy`): none documented (unverified)

- **MCP doc.** The [MCP doc](https://antigravity.google/docs/mcp.md) covers only the configured `env` and
  `--env`.
- **Adjacent: hooks.** The [hooks doc](https://antigravity.google/docs/hooks.md) passes `conversationId`
  and `rootConversationId` in the hook's stdin JSON, for hooks only.
- **Closed source.**

### Devin (`dvn`): none documented (unverified)

- **MCP doc.** The [MCP configuration doc](https://docs.devin.ai/cli/extensibility/mcp/configuration.md)
  covers the configured `env` only.
- **Adjacent: hooks.** Hooks get `session_id` in their stdin JSON, and only `DEVIN_PROJECT_DIR` in their
  environment ([hooks overview](https://docs.devin.ai/cli/extensibility/hooks/overview.md)).
- **Closed source.**

### Kiro (`kir`): none documented (unverified)

- **Docs.** The [MCP doc](https://kiro.dev/docs/mcp.md) and the [hooks doc](https://kiro.dev/docs/hooks.md)
  name no session-id variable. Hooks get session context as JSON on stdin. A search of `kiro.dev/llms-full.txt`
  finds no `*SESSION_ID` variable at all.
- **Closed source.** The current `kiro-cli` is closed source.

### Factory Droid (`fdr`): none documented (unverified)

- **MCP doc.** The [MCP doc](https://docs.factory.ai/cli/configuration/mcp.md) covers the configured `env`
  and `${NAME}` expansion only.
- **Adjacent: hooks.** The [hooks reference, Environment variables](https://docs.factory.ai/reference/hooks-reference.md)
  says Droid sets a lowercase `session_id` variable in **hook** processes only.
- **Adjacent: telemetry.** `DROID_PARENT_SESSION_ID` is an input for telemetry lineage that the user
  sets. It is not set by Droid.
- **Closed source.**

## Implications for the spec (§3)

- **Variables to read:** `CLAUDE_CODE_SESSION_ID` → `cla`, `COPILOT_AGENT_SESSION_ID` → `cpc`,
  `AGENT_SESSION_ID` → `gse`, `QWEN_CODE_SESSION_ID` → `qwn`.
- **More than one may be set.** Nested Harnesses inherit each other's environment: a goose stdio server
  launched from a Claude Code shell sees both `AGENT_SESSION_ID` and `CLAUDE_CODE_SESSION_ID`. Excluding
  every Session named this way is harmless, because each is best effort.
- **A per-call alternative.** For Codex, opencode and VS Code, the calling Session is available per call in
  `tools/call` `_meta`. Reading it would give exact exclusion that is not fixed at spawn, but it is a
  protocol-level change, not an environment check.
