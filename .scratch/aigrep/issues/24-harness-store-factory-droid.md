Type: research
Status: resolved

## Question

How does **Factory Droid** (`fdr`) store its sessions, and how can aigrep read and resume them? Verify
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

Start from aikill's path research for this tool: https://github.com/tinesoft/aikill/blob/develop/.scratch/aikill/research/agent-path-factory-droid.md. It covers *where* things live (for deletion), not how to *parse* sessions, so re-verify it and extend it.

Write the findings to `.scratch/aigrep/research/harness-store-factory-droid.md`.

## Answer

The full findings are in [`research/harness-store-factory-droid.md`](../research/harness-store-factory-droid.md).
There was no local store. Field names come from the third-party parser `sessionr`; there is no
official schema.

- **Store.** `~/.factory/sessions/<cwd with / → ->/<uuid>.jsonl` + `<uuid>.settings.json` (model,
  token usage). Sessions before v0.26.7 may be flat under `sessions/`. The Windows path and its
  folder naming are undocumented. On WSL, scan both stores. `FACTORY_HOME` is honoured only by the
  third-party parser. No project-local store.
- **Format.** JSONL: `session_start` (id, title, cwd), then `message` lines (timestamp, role,
  Anthropic-style content blocks, `visibility:"hidden"` for injected text), plus `todo_state` and
  `compaction_state`. Unknown: branch, the shell tool's shape, duration, how archive and fork are
  marked.
- **Resume.** `cd {project} && droid --resume {id}`. Since v1.21 it refuses ids from other folders.
- **Read-only.** Append-only, with no lock or WAL documented.
- **Support level.** Experimental until a real fixture confirms the shapes.
- **Where it differs:** the mock's resume needs `cd {project}`; sessions are one folder below the
  mock's root; aikill's `~/.factory/projects/` path is wrong.
