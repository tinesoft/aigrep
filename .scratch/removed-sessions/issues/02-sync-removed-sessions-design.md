# 02: Sync the removed sessions design

**What to build:** step 4 of `docs/agents/design.md`: once the maintainer confirms ticket 01 in the artifact, read it back afresh (with their adjustments) into `docs/design/`, and write the version to `docs/design/artifact-version`. Never sync a design the maintainer hasn't confirmed.

**Blocked by:** 01

**Status:** resolved

- [x] Maintainer's confirmation recorded in ticket 01
- [x] `docs/design/Main.dc.html` synced, `artifact-version` updated
- [x] The diff summarised below as the spec for tickets 05–07

## Comments

Synced from version `1798060452-3502`; `Logos.dc.html` is unchanged. The spec for the UI tickets is this commit's diff of `docs/design/Main.dc.html`, by ticket:

- **05 (marks and facet):** `REM` / `REM_WHY` (`⊘ removed` in `warn`, "removed from its store"); the mark in Results, the context strip, Split's transcript title, Tree rows, Timeline's session header and the reader header; `r` and `R` off with their toasts and the reader header line; `FACET_VALS` / `facetHint()` (a values line for every facet while it is typed, in the search box and on the start screen); the Facets block in help; the `removed` row of the Index block; in Sources, the per-harness `removed` line and count.
- **06 (setting and cleanup):** the Settings `removed` row, its TOML preview line and the lost top padding line; the `cleanup` modal (with its `setting` variant), `openCleanup()`, `D` in Sources with its hint and the title bar count, the palette entry; the toasts, `remToast()` included.
- **07 (launch modal):** the `rebuild` and `rebuildExport` modals, `rebuild()`, the can't-write error, the farewell line after quitting (`atLaunch`).
