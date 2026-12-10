Type: research
Status: resolved

## Question

How does **goose** (`gse`) store its sessions, and how can aigrep read and resume them? Verify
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

Start from aikill's path research for this tool: https://github.com/tinesoft/aikill/blob/develop/.scratch/aikill/research/agent-path-goose.md. It covers *where* things live (for deletion), not how to *parse* sessions, so re-verify it and extend it.

Write the findings to `.scratch/aigrep/research/harness-store-goose.md`.

## Answer

The full findings are in [`research/harness-store-goose.md`](../research/harness-store-goose.md), from
goose @1e8021b (v1.63.0). There was no local store.

- **Store.**
  - Linux and macOS: `~/.local/share/goose/sessions/sessions.db` (XDG on macOS too;
    `XDG_DATA_HOME` overrides it).
  - Windows: `%APPDATA%\Block\goose\data\sessions\sessions.db`.
  - `$GOOSE_PATH_ROOT` overrides all of these. Desktop and CLI share one DB. The WSL path is
    inferred.
- **Format.** SQLite tables `sessions` (`working_dir` = project) and `messages` (typed JSON
  content). The schema version is in the DB (18) and only ever adds columns. Shell, diff and code
  come from the `developer__shell` / `edit` / `write` / `text_editor` tools. Per-session `*.jsonl`
  files from before v1.10 stay next to the DB with the same ids, so deduplicate.
- **Resume.** `cd {project} && goose session --resume --session-id {id}`. The mock's
  `goose session resume --id` is wrong.
- **Read-only.** WAL mode. Open read-only with rusqlite and never through the goose CLI (it writes on
  first open). From WSL, read a copy of the DB and its WAL.
- **Where it differs from plan.md:**
  - support level partial, not experimental
  - no git branch is ever recorded
  - the Windows path is missing from the mock
