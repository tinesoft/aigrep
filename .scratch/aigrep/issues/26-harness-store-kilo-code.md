Type: research
Status: resolved

## Question

How does **Kilo Code** (`kil`) store its sessions, and how can aigrep read and resume them? Verify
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

Start from aikill's path research for this tool: https://github.com/tinesoft/aikill/blob/develop/.scratch/aikill/research/agent-path-kilocode.md. It covers *where* things live (for deletion), not how to *parse* sessions, so re-verify it and extend it.

Write the findings to `.scratch/aigrep/research/harness-store-kilo-code.md`.

## Answer

The full findings are in [`research/harness-store-kilo-code.md`](../research/harness-store-kilo-code.md).
There was no local store. The macOS and Windows paths come from source code, not docs.

- **Two eras.** A spring-2026 rebuild put the extension, JetBrains, Desktop and the `kilo` CLI (an
  opencode fork) onto one engine and one store. The old Cline/Roo-style store still exists.
- **Current store.** `~/.local/share/kilo/kilo.db` on every OS (`%USERPROFILE%\.local\share\kilo`
  on Windows, because there's no OS branching). Overrides: `KILO_DB`, `XDG_DATA_HOME`. Dev builds
  use `kilo-<channel>.db`. SQLite in WAL mode: opencode-style `project`/`session`/`message`/`part`
  tables plus `session.directory`, `model` and `session_message`. The version is the newest
  migration id. Diffs are in `storage/session_diff/<id>.json`. No per-session branch.
- **Legacy store.** `<VS Code user-data>/User/globalStorage/kilocode.kilo-code/tasks/<id>/` JSON. The
  project path is only in `state.vscdb`'s `taskHistory`. No resume (the legacy import was removed
  on 2026-08-31).
- **Resume.** `cd {directory} && kilo -s {id}`. That it works for sessions started in the IDE or
  Desktop is inferred.
- **Read-only.** Open read-only together with the `-wal` file. On `/mnt/c` or unwritable folders,
  copy the db plus its `-wal`/`-shm` to a temp dir first.
- **Where it differs from plan.md:** support full (current store), not experimental; resume exists;
  the mock path is the legacy store only. Could share a parser with `opc`.
