Type: research
Status: resolved

## Question

How does **Zed** (`zed`) store its sessions, and how can aigrep read and resume them? Verify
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

Start from aikill's path research for this tool: https://github.com/tinesoft/aikill/blob/develop/.scratch/aikill/research/agent-path-zed.md. It covers *where* things live (for deletion), not how to *parse* sessions, so re-verify it and extend it.

Write the findings to `.scratch/aigrep/research/harness-store-zed.md`.

## Answer

The full findings are in [`research/harness-store-zed.md`](../research/harness-store-zed.md). Sources are Zed's source code (@9d87420) and docs;
there was no local store to inspect.

- **Store.** `<data_dir>/threads/threads.db`, shared by every release channel:
  - macOS: `~/Library/Application Support/Zed/`
  - Linux: `$XDG_DATA_HOME/zed/`, or under `$FLATPAK_XDG_DATA_HOME` for Flatpak
  - Windows: `%LOCALAPPDATA%\Zed\`
  - WSL: the Windows path, inferred, not documented
  The only override is `--user-data-dir`, so aigrep needs a config option for it.
- **Format.** One row in `threads` per session. The `data` column is zstd-compressed JSON (versioned
  `0.3.0`); old rows may be plain JSON (`data_type='json'`). Messages are User / Agent (text,
  thinking, tool use + results) / Resume / Compaction. Shell and diff roles come from the
  `terminal` and `edit_file`/`write_file` tool calls. The branch comes from the project snapshot.
- **Project column.** It now exists: `folder_paths` / `parent_id` / `created_at` were added in
  zed PR #50249 (2026-02-26). Older rows may have NULL. This corrects aikill's finding.
- **Resume.** None by id. The nearest fallback is `zed {project}` plus Thread History. So `plan.md`'s
  "none" is right, but the reason text should say Zed reopens the project only.
- **Read-only.** Open with `?mode=ro`. It uses a rollback journal, not WAL, and has several writers.
- **Where it differs from plan.md:**
  - support level `partial`, not `experimental`
  - the mock's path is right for Linux only
  - messages have **no timestamps** (`Message.ts` assumes they do)
  - threads from external agents run inside Zed (Claude Code, Codex…) live in *their* stores, not
    `threads.db`
