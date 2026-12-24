# aigrep

History is linear: rebase onto the integration branch, then fast-forward it (`git merge --ff-only`). Never create a merge commit.

In a new Git worktree, run `pnpm install --prefer-offline` first. Why: `CONTRIBUTING.md`, "Development setup".

## Agent skills

### Issue tracker

Issues live as local markdown files under `.scratch/<feature>/`. See `docs/agents/issue-tracker.md`.

### Implementing tickets

Before implementing a ticket, or delegating or merging one, read `docs/agents/implementing.md`: the per-ticket review, the implementer's checklist, what to report.

### Triage labels

Default vocabulary: `needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`. See `docs/agents/triage-labels.md`.

### Design

`docs/design/*.dc.html` is a copy of a claude.ai design artifact. Change the design in the artifact first, and sync it locally only after the user confirms. See `docs/agents/design.md`.

### Domain docs

Single-context: one root `GLOSSARY.md` and `docs/adr/`. See `docs/agents/domain.md`.
