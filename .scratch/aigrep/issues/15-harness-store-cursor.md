Type: research
Status: resolved

## Question

How does **Cursor** (`cur`) store its sessions, and how can aigrep read and resume them? Verify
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

Start from aikill's path research for this tool: https://github.com/tinesoft/aikill/blob/develop/.scratch/aikill/research/agent-path-cursor.md. It covers *where* things live (for deletion), not how to *parse* sessions, so re-verify it and extend it.

Write the findings to `.scratch/aigrep/research/harness-store-cursor.md`.

## Answer

The full findings are in [`research/harness-store-cursor.md`](../research/harness-store-cursor.md). There
was no local store. Cursor's docs now redirect to docs.grok.com, so the CLI flags rest on forum
staff replies and search snippets.

- **Rename.** Cursor became the "Grok Build" desktop app on 2026-11-30, and its stores did not move.
  This agrees with [Harness store: Grok Build](13-harness-store-grok-build.md)'s claim (two
  independent agents). `grk` (`~/.grok`, the `grok` TUI) is a different store, so keep it a separate
  adapter. The naming question goes to the adapter-table review.
- **Stores.**
  - Main: `~/.cursor/projects/<slug>/agent-transcripts/*.jsonl` (`%USERPROFILE%\.cursor` on
    Windows). User and assistant text and tool inputs only: no tool outputs, timestamps or model.
    The slug is lossy, so take the project from `workspaceStorage`.
  - Enrichment: `<UserDir>/globalStorage/state.vscdb` (SQLite in WAL mode; `cursorDiskKV` keys
    `composerData:` and `bubbleId:` with JSON values; composer id = transcript id) +
    `workspaceStorage`. `<UserDir>` is `~/Library/Application Support/Cursor/User`,
    `~/.config/Cursor/User` or `%APPDATA%\Cursor\User`. WSL projects appear as
    `vscode-remote://wsl+…`.
  - CLI: `~/.cursor/chats/*/<id>/store.db` (`meta` + `blobs`: JSON messages and protobuf roots).
  - Unknown: where the new "Molten" Agents Window (3.32.5+) stores sessions.
- **Resume.** IDE: none. **Never pass IDE ids to the CLI**: staff say that can overwrite the
  transcript. CLI: `agent --resume {id} --workspace {project}`.
- **Support level.** Partial. One `cur` adapter over all three stores, tagging each session as IDE or
  CLI.
- **Where it differs:**
  - transcripts are the main store, not only `globalStorage`
  - resume varies per session
  - the mock's `model:'cursor-agent'` is a binary name, not a model
  - no per-session branch
  - the rebrand
