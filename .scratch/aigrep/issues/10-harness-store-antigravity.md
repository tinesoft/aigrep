Type: research
Status: resolved

## Question

How does **Antigravity** (`agy`) store its sessions, and how can aigrep read and resume them? Verify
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

Write the findings to `.scratch/aigrep/research/harness-store-antigravity.md`.

## Answer

The full findings are in [`research/harness-store-antigravity.md`](../research/harness-store-antigravity.md).
There was no local store.

- **Stores.** Each root holds `conversations/` + `brain/`:
  - `~/.gemini/antigravity-cli/`: the `agy` CLI
  - `~/.gemini/antigravity/`: the desktop app and IDE ≥ v2.6.0
  - `~/.gemini/antigravity-ide/`: IDE ≤ v2.5.5
  Windows uses `%USERPROFILE%\.gemini\…`. The docs give no per-OS paths and no env override. The WSL
  path is inferred.
- **Format.**
  - Current sessions are SQLite `conversations/<uuid>.db` (WAL) with protobuf step payloads, plus a
    readable `brain/<uuid>/.system_generated/logs/transcript_full.jsonl`. Use the JSONL first.
  - The `.db` payloads only partly decode with reverse-engineered field numbers.
  - Legacy `.pb` files are AES-256-GCM encrypted. Reading them would need the key embedded in the
    app, so **don't ship that**: metadata only, plus a Sources warning.
  - No branch or model is documented.
- **Resume.** CLI: `cd {project} && agy --conversation {id}` (`-r`/`--resume`). Desktop sessions have
  no command by id.
- **Read-only.** Copy the `.db` plus its `-wal`/`-shm` and open the copy.
- **Where it differs from plan.md:**
  - the mock path `~/.antigravity/conversations` is wrong, and the plan's path is missing the
    `-cli`/`-ide` roots
  - the format is SQLite + JSONL, not plain `.pb`
  - CLI sessions can resume (per-session again)
  - support partial, not experimental
