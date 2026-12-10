Type: research
Status: resolved

## Question

How does **Kiro** (`kir`) store its sessions, and how can aigrep read and resume them? Verify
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

Write the findings to `.scratch/aigrep/research/harness-store-kiro.md`.

## Answer

The full findings are in [`research/harness-store-kiro.md`](../research/harness-store-kiro.md). There
was no local install. The format comes from Kiro's export docs and two third-party readers, because
the CLI is closed source.

- **Stores.**
  - V3 (CLI, and apparently IDE 1.0): `$KIRO_HOME|~/.kiro/sessions/<ws-hash>/sess_<id>/`
    {`session.json`,`messages.jsonl`}.
  - CLI 2.x files: `~/.kiro/sessions/cli/<id>.json(l)`.
  - CLI 1.x/2.x SQLite: `kiro-cli/data.sqlite3` in the platform data dir (tables `conversations`,
    `conversations_v2`).
  - IDE 0.x: `<Kiro user dir>/User/globalStorage/kiro.kiroagent/`.
  - Windows and WSL for `~/.kiro` are undocumented.
- **Format.** JSON metadata (`id,title,modelId,workspacePaths,createdAt,lastModifiedAt`) plus JSONL
  events (`user`/`assistant`/`tool_call`/`tool_result`…). Kiro says the V3 layout is unstable. No
  branch field anywhere.
- **Resume.** `kiro-cli chat --resume-id {id}` from the project dir (a V2 id needs `--v3`). The oldest
  SQLite format only allows `--resume` (one conversation per folder). IDE sessions: none.
- **Where it differs from plan.md:**
  - resume is **per session** (CLI yes, IDE no), not "none" for the whole harness
  - the mock path covers only the new formats
- **Open:** whether `--resume-id` opens IDE-created sessions, and how to tell IDE sessions from CLI
  ones.
