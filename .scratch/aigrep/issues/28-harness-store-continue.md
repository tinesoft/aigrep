Type: research
Status: resolved

## Question

How does **Continue** (`cnt`) store its sessions, and how can aigrep read and resume them? Verify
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

Start from aikill's path research for this tool: https://github.com/tinesoft/aikill/blob/develop/.scratch/aikill/research/agent-path-continue.md. It covers *where* things live (for deletion), not how to *parse* sessions, so re-verify it and extend it.

Write the findings to `.scratch/aigrep/research/harness-store-continue.md`.

## Answer

The full findings are in [`research/harness-store-continue.md`](../research/harness-store-continue.md), from
source. There was no local store.

- **Store.** `~/.continue/sessions/` (`%USERPROFILE%\.continue\sessions\` on Windows), shared by the
  VS Code extension, the JetBrains plugin and the `cn` CLI. `CONTINUE_GLOBAL_DIR` overrides it. On
  WSL, scan both the Windows store and the distro's own.
- **Format.** Plain JSON. `sessions.json` is the index (`dateCreated` is epoch ms as a string).
  Sessions are `<uuid>.json` with `{sessionId,title,workspaceDirectory,history[],…}`. No version
  marker. `workspaceDirectory` is a path from the CLI but a URI from the IDE (`file://`,
  `vscode-remote://wsl+…`). No message timestamps, no branch, and the model only sometimes.
- **Read-only.** Files are rewritten in place, so retry or skip one that fails to parse.
- **Resume.** None by id. `cn --resume` reopens the newest session only. `cn --fork {id}` copies a
  session to a new id.
- **Where it differs from plan.md:**
  - support level partial, not experimental
  - resume could be `cn --fork {id}`, labelled as a fork
  - the mock's reason text is wrong (the `cn` CLI exists)
  - upstream is unmaintained
