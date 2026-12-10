Type: research
Status: resolved

## Question

How does **Mistral Vibe** (`vib`) store its sessions, and how can aigrep read and resume them? Verify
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

Write the findings to `.scratch/aigrep/research/harness-store-mistral-vibe.md`.

## Answer

The full findings are in [`research/harness-store-mistral-vibe.md`](../research/harness-store-mistral-vibe.md). Sources are mistralai/mistral-vibe v3.2.2
(@56f9435), its CHANGELOG, and ADRs 0006/0022. There was no local store to check.

- **Store.** `$VIBE_HOME` (default `~/.vibe`, `%USERPROFILE%\.vibe` on Windows) `/logs/session/`,
  which `session_logging.save_dir` in `config.toml` can override. No project-local store. The WSL
  path is inferred.
- **Format.**
  - 3.x: `unified/<session_id>/`, where `CURRENT` → `generations/` manifest →
    `projection-state.json`. The transcript is spread across `chunks/` (some gzipped) plus
    `journal/*.jsonl`. `meta.json` has the id, start/end, git branch, cwd and model. Version marker
    `mistral.vibe.unified-session-store/v1` (minor up to 12). Entries are typed message /
    tool_call / tool_result / file_change (diffs).
  - 2.x legacy: `session_<ts>_<id8>/meta.json` + `messages.jsonl`, with no message timestamps.
  - 1.x: skip.
- **Resume.** `vibe --resume {id}` (full or 8-char id, from any folder) is confirmed. Resuming a 2.x
  session imports it under a new id.
- **Read-only.** No database; writes are atomic replaces. Tolerate a half-written last journal line.
  Never open `active/*.lock`.
- **Where it differs from plan.md:**
  - support level `partial`, not `full` (a private store that keeps changing, with a new
    `layout: "log"` already waiting)
  - the data sits in `unified/`, below the mock's path
  - the `save_dir` override is missing from the plan
  - forks, subagents and 2.x imports appear as separate or duplicate sessions
  - the model is only recorded from 3.0 on
- **Unverified:** whether entries match `HistoryEntry` exactly, the shell tool's name, journal replay
  for a turn in progress, and whether an import links back to its original id.
