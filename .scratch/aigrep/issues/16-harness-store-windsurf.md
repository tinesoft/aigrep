Type: research
Status: resolved

## Question

How does **Windsurf** (`wsf`) store its sessions, and how can aigrep read and resume them? Verify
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

Start from aikill's path research for this tool: https://github.com/tinesoft/aikill/blob/develop/.scratch/aikill/research/agent-path-windsurf.md. It covers *where* things live (for deletion), not how to *parse* sessions, so re-verify it and extend it.

Write the findings to `.scratch/aigrep/research/harness-store-windsurf.md`.

## Answer

The full findings are in [`research/harness-store-windsurf.md`](../research/harness-store-windsurf.md). There
was no local install.

- **Rename.** Windsurf became Devin Desktop on 2026-06-02. Cascade was removed in v3.9.19
  (2026-09-08) and replaced by Devin Local, which runs on the Devin CLI engine (official docs and
  changelog).
- **Old Cascade store.** `~/.codeium/windsurf/cascade/<id>.pb` (`%USERPROFILE%\.codeium\…` on
  Windows; the mock is right). The files are AES-256-GCM encrypted with a **fixed key inside the
  app**, wrapping protobuf `CortexTrajectory` (project, branch, timestamps, text, maybe the model;
  tool steps unmapped). Decoding is known only from community reverse engineering. No resume:
  Devin Desktop doesn't open old Cascade chats, and the only option is an in-app migration.
- **New sessions.** The Devin CLI `sessions.db` (SQLite, undocumented tables):
  - Linux: `~/.local/share/devin/cli/`
  - Windows: `%APPDATA%\devin\cli\`
  - macOS: sources conflict between `~/Library/Application Support/devin/cli/` and the Linux path,
    so probe both
  `DEVIN_SESSIONS_DIR` moves it. It resumes with `devin -r {id}`, officially including migrated
  Windsurf sessions.
- **Where it differs from plan.md:**
  - Cascade experimental, not partial
  - the reason text should say Cascade is retired
  - Devin CLI / Devin Local is a **missing harness**: either add a new code or let `wsf` read both
    stores
