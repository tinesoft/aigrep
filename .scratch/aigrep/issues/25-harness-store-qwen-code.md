Type: research
Status: resolved

## Question

How does **Qwen Code** (`qwn`) store its sessions, and how can aigrep read and resume them? Verify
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

Start from aikill's path research for this tool: https://github.com/tinesoft/aikill/blob/develop/.scratch/aikill/research/agent-path-qwen.md. It covers *where* things live (for deletion), not how to *parse* sessions, so re-verify it and extend it.

Write the findings to `.scratch/aigrep/research/harness-store-qwen-code.md`.

## Answer

The full findings are in [`research/harness-store-qwen-code.md`](../research/harness-store-qwen-code.md), from
Qwen Code v0.29.8 @fc72147. There was no local store.

- **Store.** `~/.qwen/projects/<sanitized-cwd>/chats/<uuid>.jsonl` (+ `chats/archive/`). Windows uses
  `%USERPROFILE%\.qwen\…` with lower-cased folder names. Overrides, in order: `QWEN_HOME`,
  `QWEN_RUNTIME_DIR`, `advanced.runtimeOutputDir` (a relative value makes the store
  project-local). The folder name is lossy, so take the project from `cwd`. The WSL path is
  inferred.
- **Format.** Append-only JSONL, a tree linked by `uuid`/`parentUuid`. Every record has
  `sessionId,timestamp,cwd,gitBranch,version`. Assistant records carry `model`. Tool results carry a
  structured `fileDiff` and `shell_result`. No schema marker and no end record, so duration comes
  from the first and last timestamps. Never touch `tmp/session-writer-locks/`.
- **Resume.** `cd {project} && qwen --resume {id}` (since v0.5.0). Orphans can't be resumed.
- **Where it differs from plan.md:**
  - resume exists (plan.md and the mock say "no resume flag yet")
  - the mock path `~/.qwen/tmp` is wrong
  - support level full, not experimental
  - not a Gemini CLI store format, so no shared parser with `gem`
