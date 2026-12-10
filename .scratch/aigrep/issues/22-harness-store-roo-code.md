Type: research
Status: resolved

## Question

How does **Roo Code** (`roo`) store its sessions, and how can aigrep read and resume them? Verify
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

aikill has no prior research for this harness; start from primary sources.

Write the findings to `.scratch/aigrep/research/harness-store-roo-code.md`.

## Answer

The full findings are in [`research/harness-store-roo-code.md`](../research/harness-store-roo-code.md), from
Roo 3.53.0 source. There was no local store.

- **Store.** `<editor user-data>/User/globalStorage/rooveterinaryinc.roo-cline/tasks/<taskId>/` for
  every VS Code-family editor (Code, Insiders, Cursor, Windsurf, VSCodium), for
  `~/.vscode-server/data` remotes, and for the Windows side seen from WSL. The nightly build uses
  `…roo-code-nightly`. The VS Code setting `roo-cline.customStoragePath` overrides it. The `roo` CLI
  stores in `~/.vscode-mock/global-storage/tasks/`.
- **Format.** Per-task `ui_messages.json`, `api_conversation_history.json`, `task_metadata.json` and
  (≥3.49) `history_item.json`. Before 3.49 the task list was in `state.vscdb` (`taskHistory`).
  Writes are atomic renames, so skip `*.tmp` files and `*.lock` folders. No branch. The model only
  appears as a `<model>` tag in the environment details. Ids are UUIDv7, UUIDv4 or ms timestamps.
- **Resume.** The extension: none. The CLI: `cd {project} && roo --session-id {id}`.
- **Where it differs from plan.md:**
  - resume is **per store** (the CLI can resume)
  - upstream was archived on 2026-05-15
  - the mock path is incomplete
- **Shared parser with Cline.** The same three files and message format. Differences: the
  extension folder, id shapes, where the task index lives, the project field (`workspace` vs
  `cwdOnTaskInitialization`), and the metadata field names.
