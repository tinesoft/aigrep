Type: research
Status: resolved

## Question

How does **GitHub Copilot CLI** (`cpc`) store its sessions, and how can aigrep read and resume them? Verify
against primary sources (official docs, the tool's source code or changelogs) and say so
explicitly when sources are silent. Treat the mock store path and resume command in
`docs/design/plan.md` / `Main.dc.html` as **unverified**.

- **Store location(s)** on macOS, Linux, Windows, and WSL (a Windows-side store seen from WSL),
  including env-var overrides and project-local stores.
- **Format and schema.** JSONL / JSON / SQLite (which tables and keys) / Markdown / protobuf;
  schema version markers; how one session maps onto files or rows.
- **Fields aigrep needs** (see `Session`/`Message` in `plan.md`): session id, project path
  (and how to tell an orphan), git branch, model, timestamps and duration, and each message's role
  (user / agent / tool / shell / diff / code), code blocks, diffs, shell commands and output, and
  files touched.
- **Resume.** The exact command and flags that resume a session by id, run from the project dir, or
  the precise reason there is none. Confirm or correct the `plan.md` table's entry.
- **Read-only safety.** Is the store held open or locked while the harness runs (WAL, LevelDB
  locks)? How can it be read without ever writing?
- **Support level.** Does the evidence back `plan.md`'s full / partial / experimental? Recommend.
- **Fixture plan.** A minimal, secret-free sample (a few sessions covering every role) to commit as
  an adapter test fixture, and how to get it.

Start from aikill's path research for this tool: https://github.com/tinesoft/aikill/blob/develop/.scratch/aikill/research/agent-path-copilot.md. It covers *where* things live (for deletion), not how to *parse* sessions, so re-verify it and extend it.

Write the findings to `.scratch/aigrep/research/harness-store-copilot-cli.md`.

## Answer

The full findings are in [`research/harness-store-copilot-cli.md`](../research/harness-store-copilot-cli.md).
Sources: the `@github/copilot` 1.0.124 package (help, JSON schemas, DB schema, changelog), read
without running it. The docs.github.com pages were rate-limited, so only their search summaries
were seen.

- **Store.** `$COPILOT_HOME` (default `~/.copilot`, `%USERPROFILE%\.copilot` on Windows)
  `/session-state/<uuid>/`. On Linux, also glob the older `$XDG_STATE_HOME/.copilot` and
  `$XDG_CONFIG_HOME/.copilot`. The WSL path is inferred. No project-local store.
- **Format.** `events.jsonl` (published JSON Schema; lines are `{id,timestamp,parentId,type,data}`;
  the version is in `session.start.data.version`) + `workspace.yaml` (`cwd`, `git_root`, `branch`,
  `name`, timestamps). Roles come from `user.message`, `assistant.message`, `tool.execution_*`,
  `tool.shell_output` (output + exit code) and `fileEdits`/`detailedContent` (diffs). Skip
  `checkpoint:true` duplicates. Don't read `session-store.db` (a lossy FTS index).
- **Resume.** `copilot --resume {id}` (it switches to the session's folder itself). Pass
  `COPILOT_HOME` through. **An unknown id silently creates a new session**, so only offer resume when
  the session folder exists.
- **Support level.** Full, as planned. Unconfirmed: the lock-file name, and the old flat
  `<id>.jsonl` format (dropped upstream).
