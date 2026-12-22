# 02: Sync the confirmed semantic design

**What to build:** once the maintainer confirms ticket 01's design in the artifact, sync it to `docs/design/` and update `docs/design/plan.md` and `docs/design/design.md` (every "v1.1" stub, the query bar, status bar, Index block and Settings rows). Step 4 of "Changing the design first" in `docs/agents/design.md`.

See the [semantic search spec](../spec.md).

**Blocked by:** 01 (and the maintainer's confirmation)

**Status:** resolved

- [x] Artifact read afresh, `docs/design/*.dc.html` and `artifact-version` updated
- [x] `plan.md` and `design.md` describe semantic mode as built, with no "coming in v1.1"
- [x] The diff of `Main.dc.html` is linked from ticket 08 as its UI spec

## Comments

- Synced from artifact version `1797714074-e0ef`, the maintainer-confirmed first pass of ticket 01 with no hand edits. `plan.md` covers the mode cycle, the grammar and ranking, the query box and start box states, the status bar, the Index block and the CLI. The Settings rows (the `match mode` options and the `semantic search` row) are only in the prototype, `settingsRows()`.
- UI spec for ticket 08: `git diff` of `docs/design/Main.dc.html` in the commit that closed this ticket.
