# 10: Count vanished sessions in the rebuild guard, and narrow `--yes` for `--semantic`

**What to build:** two changes the maintainer decided after ticket 04.

1. A rebuild also asks (or refuses) for sessions whose store file disappeared after the last rescan. They aren't marked removed yet, but a rebuild can't bring them back either.
2. In `aigrep index --semantic --yes`, `--yes` confirms the model download only, never dropping removed sessions.

See the [spec](../spec.md), "Rebuilds", and ticket 04's Comments.

**Blocked by:** 04

**Status:** ready-for-agent

- [ ] The guard's count covers sessions whose every store file is gone, as well as those marked removed; the export writes them too, and the per-harness counts agree
- [ ] A session with another copy still in a store is not counted
- [ ] `aigrep index --semantic --yes` without `--rebuild` or `--prune` refuses a rebuild that would drop removed sessions, leaving the Index untouched; the message says how to confirm
- [ ] The help text, the spec and ADR 0007 say so
- [ ] Tests

## Comments
