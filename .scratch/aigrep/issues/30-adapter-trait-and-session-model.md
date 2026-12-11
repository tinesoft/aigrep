Type: grilling
Status: open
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
