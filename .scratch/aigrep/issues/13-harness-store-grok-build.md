Type: research
Status: resolved

## Question

How does **Grok Build** (`grk`) store its sessions, and how can aigrep read and resume them? Verify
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

Write the findings to `.scratch/aigrep/research/harness-store-grok-build.md`.

## Answer

The full findings are in [`research/harness-store-grok-build.md`](../research/harness-store-grok-build.md).
Source: github.com/xai-org/grok-build (Apache-2.0, open up to v1.0.45; 2.x is closed), plus docs and
changelog. There was no local store.

- **Store.** `$GROK_HOME` (default `~/.grok`, `%USERPROFILE%\.grok` on Windows)
  `/sessions/<url-encoded-cwd>/<session-id>/`. Paths over 255 bytes become a hashed folder with a
  `.cwd` file. The WSL path is inferred. No project-local store.
- **Format.** `summary.json` (id, cwd, `head_branch`, `current_model_id`, created / updated /
  last-active, title, fork/subagent/worktree fields) + `updates.jsonl` (one ACP `session/update`
  per line; concatenate the text chunks; shell, diff and tool come from
  `tool_call`/`tool_call_update`). Append-only or atomic writes. Skip
  `sessions/session_search.sqlite`. No schema version.
- **Resume.** `grok --resume {id}` (`-r`), from the project dir (ids from other folders still
  resolve).
- **Support level.** Full, provisionally: the 2.x layout is unconfirmed until a real capture.
- **Where it differs:** a folder per session, not a file; the mock's model `grok-code` doesn't
  exist.
- **Surprising claims to double-check before acting on them:** the agent says the product is
  published by "SpaceXAI", that Cursor's desktop app has also been called "Grok Build" since
  2026-11-30 (the `cur` row's name may need revisiting), and that the legacy `cursor-agent` CLI
  (`~/.cursor` chats) has no row. The Cursor research should confirm or refute all three.
