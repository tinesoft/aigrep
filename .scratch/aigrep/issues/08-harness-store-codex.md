Type: research
Status: resolved

## Question

How does **Codex CLI** (`cdx`) store its sessions, and how can aigrep read and resume them? Verify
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

Start from aikill's path research for this tool: https://github.com/tinesoft/aikill/blob/develop/.scratch/aikill/research/agent-path-codex.md. It covers *where* things live (for deletion), not how to *parse* sessions, so re-verify it and extend it.

Write the findings to `.scratch/aigrep/research/harness-store-codex.md`.

## Answer

The full findings are in [`research/harness-store-codex.md`](../research/harness-store-codex.md), from
`openai/codex` @42c3109. There was no local store.

- **Store.** `$CODEX_HOME` or `~/.codex` (`%USERPROFILE%\.codex` on Windows), with
  `sessions/YYYY/MM/DD/rollout-<ts>-<uuidv7>.jsonl` and a flat `archived_sessions/`. Files may be
  `.jsonl.zst`. No project-local store. The WSL path is inferred.
- **Format.** JSONL `{timestamp,type,payload}`. The first `session_meta` line has the id, cwd and
  `git.{commit_hash,branch,repository_url}`. The model is in `turn_context`. Messages come from
  `response_item` lines (present in both the legacy and paginated formats). Command output is not a
  separate event. The SQLite files are derived copies; don't use them.
- **Resume.** `codex resume {id}` from the project dir is confirmed. Archived sessions get an unarchive
  prompt. Untested: sessions started with `codex exec`.
- **Read-only.** Append-only and no locks. Tolerate a partial last line and `.zst` renames.
- **Where it differs from plan.md:** support stays full; the mock path is missing `archived_sessions/`,
  `.zst` and `CODEX_HOME`; the model isn't in `session_meta`; aikill used the SQLite column names,
  not the JSONL field names.
