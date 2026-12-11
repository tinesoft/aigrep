Type: grilling
Status: resolved
Blocked by: 29

## Question

What does the adapter contract and the `Session`/`Message` model look like, now that the research
has shown `plan.md`'s model is too thin? Decide:

- **How per-session resume is carried.** [Reconcile the adapter table](29-reconcile-adapter-table.md)
  fixed that resume is per session (a command template with `{id}`, `{project}`, `{source_path}`, or a
  reason) and which harnesses resume only from the project folder; decide where that lives (per store,
  per session) and how an adapter tags a session's store (Cursor, Kiro, Cline, Kilo, Antigravity: CLI vs
  IDE).
- **Optional fields.** `Message.ts` (Zed, Continue and Aider have none), branch (often missing), and
  model per message vs per session (Claude Code changes it within a session).
- **Session title** (Claude Code `ai-title`, Copilot, Continue, Grok, Kiro).
- **Parent and child sessions:** subagents, forks and imports (Claude Code, Vibe, Grok).
  Subagent worktree folders must not show as false orphans.
- **Deduplication.** By id within a harness (legacy copies in goose, opencode, Vibe, Cline A/B/C) and across harnesses (Cline `importedFrom` Claude Code / Codex / opencode).
- **Synthetic ids** where the harness has none (Aider: source path + header timestamp).
- **Adapter shape.** Streaming (aikill uses one scoped thread per adapter feeding a channel),
  several stores per adapter, adapter warnings (unknown or newer schema versions), support level,
  and parser sharing (Cline/Kilo-legacy; opencode/Kilo).
- **Fixture layout and the read-only guard test.**

Input from [Exit actions](05-exit-actions.md): each session also needs a `resume_needs_project`
flag (the list is in `plan.md`'s adapter table), so the orphan modal can disable "resume in ~". Resume templates are split with shell-words rules, and values are filled in for each
argument after splitting.

## Answer

Decided in a grilling session on 2026-12-11. Every recommendation was accepted (12 questions). The
model and contract are written into [`plan.md`](../../../docs/design/plan.md) (*Data model* and *Adapter
contract*, replacing the thin model), the glossary gained *Subagent session*, *Fork* and *Imported
session*, and the prototype [`Main.dc.html`](../../../docs/design/Main.dc.html) gained the reader's
`↳ subagent of` line and `(no project)` sessions.

- **Resume lives on a static store descriptor.** Each adapter declares its stores (`cli`, `ide`,
  `legacy`, … with a label, a dedup priority and `Command { template, from_project }` or
  `Unavailable { reason }`). Each session records its store id. A session may only switch resume
  *off*, with a reason (`resume_off`), never add one. `from_project` is the orphan modal's
  `resume_needs_project`.
- **Optional fields.** `Message.ts`, `Message.model` and `Session.branch` are optional.
  `Session.started`/`updated` are required, falling back to the harness time, then the store row time,
  then the file mtime. `duration` is derived. `Session.models` lists the distinct models, most used
  first, and `model:` matches any of them. Times are stored in UTC and shown in local time.
- **Title:** `title: Option`, redacted and indexed, included in `--json` and export front matter, not
  shown in the TUI in v1, and with no fallback.
- **Subagents** are their own sessions (`kind: Subagent`, `parent`). They take the parent's project
  (no false orphans from worktrees), and their resume is off ("subagent · resume the parent session").
  The reader shows `↳ subagent of <id>`. **Forks** are plain sessions with `forked_from` recorded
  only, and index only their own file's messages.
- **Dedup within a harness:** the index keeps every copy, keyed by `(harness, id, store file)`. The
  writer marks the highest-priority surviving copy `visible` after each batch, and queries see visible
  copies only. **Across harnesses:** keep both, linked by `imported_from`.
- **Synthetic ids (Aider):** `<8 hex of blake3(source_path)>-<YYYYMMDDTHHMMSS>[-n]`, with
  `synthetic_id: true` (copy-id greyed out). Resume uses `{source_path}`.
- **One role per message:** adapters split mixed records in order. The message is
  `{ idx, role, ts?, model?, text, lang?, files }`, which replaces `code`/`diff_lines`/`shell_output`.
- **No project:** `project: Option`, grouped under `(no project)`, not an orphan. cd, editor and pane
  are off, from-project resume is off ("no project recorded"), and `project:` never matches.
- **Adapter trait:** `info()`, `discover(&Env) -> Vec<StoreFile>`, and
  `read(&StoreFile, &Env, &mut dyn Sink)`, which emits sessions and typed warnings (`UnknownSchema`,
  `Encrypted`, `ParseErrors`, `StoreUnreadable`). `Env` is injected. The core makes SQLite snapshot
  copies. There is one scoped thread per adapter. A parse error skips a record, never the adapter.
  Shared formats are plain modules. A static registry lists the adapters in table order.
- **Fixtures:** `crates/aigrep-core/tests/fixtures/<code>/home/…` (real layout under a fake home, one
  folder per store generation, scrubbed, with fake tokens), plus an `insta` snapshot per adapter.
  **Guard test:** a recursively read-only copy, a full index through the real writer, then an
  identical tree manifest with no new files. It runs on Linux, macOS and Windows CI.
- **One OS per aig:** no WSL ↔ Windows bridge in v1 (ruled out of scope).
- **Orphan isn't stored:** each distinct project is `stat`ed at startup, and a failed `enter`/`r`
  opens the orphan modal.

No ADR: each choice is cheap to change before the build starts.
