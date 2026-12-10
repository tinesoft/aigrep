Type: research
Status: resolved

## Question

How does **Gemini CLI (legacy)** (`gem`) store its sessions, and how can aigrep read and resume them? Verify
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

Start from aikill's path research for this tool: https://github.com/tinesoft/aikill/blob/develop/.scratch/aikill/research/agent-path-gemini.md. It covers *where* things live (for deletion), not how to *parse* sessions, so re-verify it and extend it.

Write the findings to `.scratch/aigrep/research/harness-store-gemini-cli.md`.

## Answer

The full findings are in [`research/harness-store-gemini-cli.md`](../research/harness-store-gemini-cli.md). Source: gemini-cli main @81ea1a3 (stable
v0.73.0). There was no local store to check.

- **"Legacy" is accurate.** Free and AI Pro/Ultra users moved to Antigravity CLI on 2026-06-18.
  Enterprise users still get releases, so new sessions keep appearing.
- **Store.** `<home>/.gemini/tmp/<slug>/chats/` on every OS (`<home>` = `$GEMINI_CLI_HOME` or the
  user's home). Under the macOS Seatbelt sandbox it is `~/.cache/.gemini/…`. Folders made before
  v0.29 use a sha256 hash instead of a readable slug. No project-local store. The WSL path is
  inferred. Claim only `tmp/*/chats`, because Antigravity shares `~/.gemini`.
- **Format.**
  - Append-only JSONL, `session-<ts>-<id8>.jsonl`. Files before v0.39 are single-object `.json`.
  - Since v0.64 some lines edit earlier ones (`$set`/`$patch`/`$rewindTo`), and a changed message is
    re-appended under the same id.
  - No schema version field. Subagent sessions are in `chats/<parentId>/`.
  - The project path comes from `tmp/<slug>/.project_root` (lower-cased on Windows) or
    `projects.json`, not from the session file.
- **Resume.** `cd {project} && gemini --resume {full-uuid}`. Only from the project dir, and not for
  subagent sessions or orphans.
- **Support level.** Full, as planned.
- **Where it differs from plan.md and the mock:**
  - no branch is ever recorded (the mock's `br:'main'` is wrong)
  - the model is per message, so the session model has to be derived
  - the mock's path is missing the `$GEMINI_CLI_HOME` override, the Seatbelt root, legacy `.json`
    files, hash-named folders and subagent subfolders
  - the resume command is right but must run from the project dir
- **Adapter must handle:**
  - tool results stored as `type:"user"` (don't show them as the user's words)
  - `.json` + `.jsonl` duplicates of one session after a resume (deduplicate by id)
  - the 30-day retention sweep
  - never taking the lock on `projects.json`
  - `logs.json` exists but holds user prompts only (a correction to aikill)
