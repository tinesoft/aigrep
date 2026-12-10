Type: research
Status: resolved

## Question

How does **Aider** (`aid`) store its sessions, and how can aigrep read and resume them? Verify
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

Start from aikill's path research for this tool: https://github.com/tinesoft/aikill/blob/develop/.scratch/aikill/research/agent-path-aider.md. It covers *where* things live (for deletion), not how to *parse* sessions, so re-verify it and extend it.

Write the findings to `.scratch/aigrep/research/harness-store-aider.md`.

## Answer

The full findings are in [`research/harness-store-aider.md`](../research/harness-store-aider.md). Sources: Aider source @5dc9490 (v0.86.3.dev), its
docs and changelog, and a real 1,133-session history fixture. There was no local install.

- **Store.** No global store (`~/.aider/` is caches and config only). Each project has
  `<git root or cwd>/.aider.chat.history.md`, on every OS. It can be moved with
  `--chat-history-file`, `AIDER_CHAT_HISTORY_FILE`, `.aider.conf.yml` or `.env`, so a fixed glob
  misses renamed files. From WSL, a Windows-side file is only found if a scan root covers
  `/mnt/c/…`, and it has CRLF endings.
- **Format.** Append-only Markdown with no schema marker and no locks.
  - Sessions start with an exact `# aider chat started at YYYY-MM-DD HH:MM:SS` line (local time, no
    zone). Drop empty sessions: only 679 of 1,133 have any user message.
  - Roles: `#### ` = user, `> ` = tool/Aider output, anything else = agent.
  - Model comes from `> Model:` / `> Main model:` lines, files touched from `> Applied edit to`.
  - Missing: session id, branch, per-message timestamps, shell output (only the commands) and real
    diffs (only edit blocks).
- **Resume.** `cd {project} && aider --restore-chat-history --chat-history-file {source_path}`. It
  restores the **whole file** (all sessions flattened, maybe summarised), not one session, and takes
  no id.
- **Support level.** Partial, as planned.
- **Where it differs from plan.md and the mock:**
  - the resume command needs `{project}`/`{source_path}` placeholders, not an `{id}` template
  - session counts must count headers, not files
  - a synthetic session id is needed (for example the source path plus the header timestamp)
  - aikill's research is wrong: `#### ` marks user prompts, not session headers
