Type: research
Status: resolved

## Question

How does **opencode** (`opc`) store its sessions, and how can aigrep read and resume them? Verify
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

Start from aikill's path research for this tool: https://github.com/tinesoft/aikill/blob/develop/.scratch/aikill/research/agent-path-opencode.md. It covers *where* things live (for deletion), not how to *parse* sessions, so re-verify it and extend it.

Write the findings to `.scratch/aigrep/research/harness-store-opencode.md`.

## Answer

The full findings are in [`research/harness-store-opencode.md`](../research/harness-store-opencode.md). There
was no local install, and the v2 tool-output JSON wasn't traced end to end.

- **Store.** `~/.local/share/opencode/` on every OS (`%USERPROFILE%\.local\share\opencode` on
  Windows, not `%APPDATA%`). `XDG_DATA_HOME` moves the root and `OPENCODE_DB` the database
  (dev builds use `opencode-<channel>.db`). No project-local store.
- **Three layouts:**
  - ≤ v1.1: JSON `storage/{session,message,part}/…`
  - v1.2–1.19 (from 2026-02): `opencode.db` tables `session`/`message`/`part`
  - ≥ v2.0 (from 2026-09): `session_v2`/`session_message`/`session_part`
  Migrations copy and never delete, keeping ids, so read the newest layout first and skip ids
  already seen.
- **Resume.** `opencode --session {id}` (`-s`). In v2 an unknown id silently creates a new session.
- **Read-only.** The DB stays open in WAL mode while the background server runs. `plan.md`'s
  `?mode=ro&immutable=1` **would miss recent messages or read corrupt pages**: use `mode=ro`, or copy
  the db + `-wal`/`-shm`. (This feeds [Index design](04-index-design.md).)
- **Where it differs:** the mock path is the legacy JSON layout only; no branch is stored (the mock
  shows one). Support stays full. Kilo Code's current store is an opencode-fork schema, so the
  parser could be shared.
