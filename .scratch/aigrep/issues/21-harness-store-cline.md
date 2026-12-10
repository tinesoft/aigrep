Type: research
Status: resolved

## Question

How does **Cline** (`cln`) store its sessions, and how can aigrep read and resume them? Verify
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

Start from aikill's path research for this tool: https://github.com/tinesoft/aikill/blob/develop/.scratch/aikill/research/agent-path-cline.md. It covers *where* things live (for deletion), not how to *parse* sessions, so re-verify it and extend it.

Write the findings to `.scratch/aigrep/research/harness-store-cline.md`.

## Answer

The full findings are in [`research/harness-store-cline.md`](../research/harness-store-cline.md), from
Cline source. There was no local store.

- **Stores** (a rollout flag picks the bundle, so scan all three and deduplicate ids):
  - A, legacy, VS Code-family: `<editor>/User/globalStorage/saoudrizwan.claude-dev/tasks/<id>/` +
    `state/taskHistory.json`
  - B, legacy, JetBrains and the old CLI: `~/.cline/data/tasks/<id>/` + `state/taskHistory.json`
  - C, the "next" SDK bundle and CLI 3.x: `~/.cline/data/sessions/<id>/{<id>.json,
    <id>.messages.json}` + the `db/sessions.db` index (WAL; skip it)
  Overrides: `CLINE_DIR`, `CLINE_DATA_DIR`, `CLINE_SESSION_DATA_DIR`, `CLINE_DB_DATA_DIR`.
- **Format.** A and B: `api_conversation_history.json`, `ui_messages.json`, `task_metadata.json`,
  unversioned, with the project in `cwdOnTaskInitialization`. C: a v1 manifest (cwd, model,
  timestamps) plus v1 messages. The branch is only recoverable from `latestGitBranchName` in prompt
  text.
- **Resume.** Store C: `cd {project} && cline --id {id}`. A and B: none (History panel only).
- **Support level.** Full if resume can vary per session, otherwise partial.
- **Where it differs from plan.md:**
  - resume varies per session
  - the mock path only covers A
  - aikill was wrong: the task index is `taskHistory.json`, not `state.vscdb`
  - store C can **import** Claude Code, Codex and opencode sessions (`metadata.importedFrom`); skip
    or deduplicate them against `cla`/`cdx`/`opc`
