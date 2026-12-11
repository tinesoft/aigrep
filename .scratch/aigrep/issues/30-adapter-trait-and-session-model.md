Type: grilling
Status: open
Blocked by: 29

## Question

What does the adapter contract and the `Session`/`Message` model look like, now that the research
has shown `plan.md`'s model is too thin? Decide:

- **Resume per session or per store**, not per harness: a command template (with `{id}`,
  `{project}`, `{source_path}`) or a reason, attached to each session.
- **Optional fields.** `Message.ts` (Zed, Continue and Aider have none), branch (often missing), and
  model per message vs per session (Claude Code and Gemini change it within a session).
- **Session title** (Claude Code `ai-title`, Copilot, Continue, Grok, Kiro).
- **Parent and child sessions:** subagents, forks and imports (Claude Code, Gemini, Vibe, Grok).
  Subagent worktree folders must not show as false orphans.
- **Deduplication.** By id within a harness (legacy copies in goose, Gemini, opencode, Vibe, Cline
  A/B/C) and across harnesses (Cline `importedFrom` Claude Code / Codex / opencode).
- **Synthetic ids** where the harness has none (Aider: source path + header timestamp).
- **Adapter shape.** Streaming (aikill uses one scoped thread per adapter feeding a channel),
  several stores per adapter, adapter warnings (unknown or newer schema versions), support level,
  and parser sharing (Cline/Roo/Kilo-legacy; opencode/Kilo).
- **Fixture layout and the read-only guard test.**

Input from [Exit actions](05-exit-actions.md): each session also needs a `resume_needs_project`
flag (Gemini CLI, Factory Droid, Aider, probably Qwen Code), so the orphan modal can disable
"resume in ~". Resume templates are split with shell-words rules, and values are filled in for each
argument after splitting.
