Type: research
Status: resolved

## Question

How does **Claude Code** (`cla`) store its sessions, and how can aigrep read and resume them? Verify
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

Start from aikill's path research for this tool: https://github.com/tinesoft/aikill/blob/develop/.scratch/aikill/research/agent-path-claude.md. It covers *where* things live (for deletion), not how to *parse* sessions, so re-verify it and extend it.

Write the findings to `.scratch/aigrep/research/harness-store-claude-code.md`.

## Answer

The full findings are in [`research/harness-store-claude-code.md`](../research/harness-store-claude-code.md). Sources are the code.claude.com docs plus
a read-only look at a local store (Claude Code 2.1.341).

- **Store.** `$CLAUDE_CONFIG_DIR` or else `~/.claude` (`%USERPROFILE%\.claude` on Windows), then
  `projects/<sanitized-project>/<session-id>.jsonl`. There's no XDG location and no project-local
  store. From WSL, also scan `/mnt/c/Users/*/.claude/projects`.
- **Format.** Append-only JSONL, one file per session. The schema is internal and unversioned (the
  per-line `version` is the CLI version). The project folder name is lossy, so read the project from
  each line's `cwd`. Subagent transcripts are in `<session>/subagents/*.jsonl`, and large tool
  outputs are in `<session>/tool-results/`.
- **Resume.** `claude --resume {id}` is confirmed. Run it from the project dir.
- **Read-only.** No locks. The adapter must tolerate a half-written last line and skip
  `.orphaned-*`/`.superseded-*` files (the 30-day `cleanupPeriodDays` sweep).
- **Support level.** Full, as planned. Show a Sources warning when `version` is newer than the newest
  tested.
- **Where it differs from plan.md:**
  - skip `api-request-blob` records, which duplicate the whole conversation and would double every
    hit
  - branch and model can change within one session, so `Session` holding one value of each is lossy
  - the `ai-title` record gives a session title the model doesn't have
  - subagent transcripts carry worktree `cwd`s that are often deleted, which would show as false
    orphans
- **Unverified:** compaction records, MultiEdit/NotebookEdit result shapes, `parentUuid` branching.
