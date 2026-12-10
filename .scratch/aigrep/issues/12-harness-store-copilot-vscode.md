Type: research
Status: resolved

## Question

How does **GitHub Copilot (VS Code)** (`cpv`) store its sessions, and how can aigrep read and resume them? Verify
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

Start from aikill's path research for this tool: https://github.com/tinesoft/aikill/blob/develop/.scratch/aikill/research/agent-path-copilot.md. It covers *where* things live (for deletion), not how to *parse* sessions, so re-verify it and extend it.

Write the findings to `.scratch/aigrep/research/harness-store-copilot-vscode.md`.

## Answer

The full findings are in [`research/harness-store-copilot-vscode.md`](../research/harness-store-copilot-vscode.md),
from microsoft/vscode @90721649 and the official docs. There was no local store.

- **Store.** The VS Code user dir (`~/Library/Application Support/Code`,
  `${XDG_CONFIG_HOME:-~/.config}/Code`, `%APPDATA%\Code`), plus `Code - Insiders`, with
  `VSCODE_PORTABLE` / `VSCODE_APPDATA` / `--user-data-dir` overrides. From WSL, read the Windows
  copy.
  - Sessions: `User/workspaceStorage/<wsId>/chatSessions/<id>.jsonl`. `<wsId>` is a salted hash,
    so list the folders; `workspace.json` gives the project URI.
  - Also: `User/globalStorage/emptyWindowChatSessions/` and `transferredChatSessions/`.
  - Remote, WSL and devcontainer chats are stored on the client with `vscode-remote://` URIs. The
    server only holds `session-store.db`.
- **Format.** Since 1.109 each `.jsonl` is a change log: the first line is the whole session and
  later lines patch it, so replay them in order. Every field is readable (model, timestamps,
  branch on recent sessions, terminal commands + output, edits, files).
  `globalStorage/github.copilot-chat/session-store.db` is a secondary index (replies truncated at
  5000 chars), used only to fill gaps.
- **Resume.** None. The reason text should point to `code {project}` and the chat history.
- **Read-only.** No locks; skip a bad last line. SQLite: `mode=ro`, or a temp copy if that fails.
- **Support level.** Partial (no resume, an undocumented format that changes often), but parse it
  fully.
- **Where it differs:** the mock path is incomplete; it's a change log, not "chatSessions JSON";
  remote sessions are on the client.
