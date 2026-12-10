Type: research
Status: resolved

## Question

How does **Amp** (`amp`) store its sessions, and how can aigrep read and resume them? Verify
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

Start from aikill's path research for this tool: https://github.com/tinesoft/aikill/blob/develop/.scratch/aikill/research/agent-path-amp.md. It covers *where* things live (for deletion), not how to *parse* sessions, so re-verify it and extend it.

Write the findings to `.scratch/aigrep/research/harness-store-amp.md`.

## Answer

The full findings are in [`research/harness-store-amp.md`](../research/harness-store-amp.md). The
shipped code of six releases (2025-09 → 2026-12-10) was searched, plus the docs and security page.
There was no local install.

- **Main finding.** Builds up to at least 2026-03-01 wrote `T-<uuid>.json` per thread. From the
  2026-04-01 build on, threads live on Amp's servers. Old files are never deleted, so aigrep can
  only index leftovers.
- **Store.** `${XDG_DATA_HOME:-~/.local/share}/amp/threads/T-*.json` on Linux and macOS (not
  `~/Library`), `%USERPROFILE%\.local\share\amp\threads` on Windows. No per-project store.
  `AMP_HOME` is the install folder, not the data folder (aikill was wrong).
- **Format.** JSON: `v` (an edit counter, **not** a schema version), `id`, `created` (ms), `title`,
  `agentMode`, `messages[]` (text, thinking, `tool_use`/`tool_result`; `Bash` → shell;
  `edit_file`/`create_file`/`apply_patch` → diff), the project from `env.initial.trees[0].uri`,
  `relationships[]`. No branch and no reliable model. No database or locks.
- **Resume.** `amp threads continue {id}`. It needs network + `amp login`, and archived threads must
  be unarchived first.
- **Support level.** Experimental, leftovers only. Sources should say that current Amp keeps
  threads on ampcode.com. Full coverage would mean shelling out to `amp threads export`, which
  breaks local-only.
- **Where it differs:** the mock path is pre-April-2026 only; the mock's "schema v3" warning
  misreads `v`; the session count is frozen, often zero.
