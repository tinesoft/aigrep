# 01: Design removed sessions in the artifact

**What to build:** the design artifact shows every state removed sessions add, so the maintainer can confirm the copy and layout before any UI code. This is the design ticket of `docs/agents/design.md` ("Changing the design first"): steps 1–3, ending at the publish, then `Status: ready-for-human`.

See the [removed sessions spec](../spec.md), "Surfaces", "Setting", "Cleanup" and "Rebuilds".

**Blocked by:** none

**Status:** resolved

- [x] Results and reader: the removed mark (glyph, colour, copy), shown at least once in the sample data
- [x] Resume and reveal off on a removed session, with the one-line reason (toast or hint)
- [x] Query: `removed:yes|no` in facet completion and help
- [x] Settings › Index: a `removed` row (keep / delete) with its help text, and `removed = "keep"` in the TOML preview
- [x] Switching to `delete`: the confirmation modal with the count
- [x] Sources screen: the removed count and the cleanup action with its confirmation; command palette entry
- [x] Toast after a `config.toml` edit to `delete` dropped sessions
- [x] Launch modal: "Index format changed · rebuilding drops N removed sessions", export / rebuild / quit, and the export folder prompt; a gallery entry for it
- [x] Start screen Index block: the removed count, if the design wants it there
- [x] Script checked with `node --check`; published; version noted below
- [x] Confirmed by the maintainer in the artifact

## Comments

### Version `1798058555-e017` (over `1797714074-e0ef`), only `project/Main.dc.html`

Open https://claude.ai/artifact/5wr7Lfg5tWtgYBmcumiodt, click the terminal, press `esc` (leaves the search box), then `` ` `` for the palette. Type `removed`, `launch` or `config` to filter the new "Preview:" entries, `enter` to open one. `t` switches the theme outside modals.

**What changed, and the keys**

- **Mark:** `⊘ removed` in the `warn` colour. In Results it takes the place of the session id (next to `✗ folder deleted` when both apply); also in the context strip, Split's transcript title, Tree session rows, Timeline's session header and the reader header. Two sample sessions carry it (`cla` 6d25e7a9, `cdx` a4c8e2b1). See "Removed session · results" and "· transcript".
- **Resume and reveal off:** `r` and `R` show a toast ending in "removed from its store"; the reader header says "resume and reveal: n/a — removed from its store". cd, editor and pane stay on, since the folder may exist. Try `r` and `R` in "Removed session · transcript".
- **Query:** `removed:yes|no` (and `-removed:`) filters. While a facet is typed, the search box's bottom line shows its values ("Typing the removed: facet"); the start screen shows them in its facets line. Help (`?`) gains a Facets block.
- **Settings › Index:** a `removed sessions` row (keep / delete) with help text, and `removed = "keep"` in the TOML preview. `s`, move to the row, `→`: switching to delete asks first, with the count. Shortcut: "Settings · removed set to delete".
- **Sources:** the count in the title bar, a `removed` line per harness, and `D` to clean up, with a confirmation. `S` then `D`, or the palette's "Clean up removed sessions". With none left, a toast says so.
- **`config.toml` toast:** "config.toml set to delete · toast".
- **Launch modal:** "Launch · index format changed": `enter` export, `r` rebuild, `q` or `esc` quit (any key then relaunches into the modal). "Launch · export folder": the editable folder; a path outside `~` shows the can't-write error.
- **Index block:** a `removed` row. It is in the Results layout's lower band; the start screen itself has no Index block, so nothing was added there.
- Dropping sessions updates the counts and results until you open another preview.

**For the maintainer to rule on**

1. The mark: `⊘ removed` in `warn`, against `bad` (kept for "folder deleted") or `dim`.
2. Facet completion: neither the prototype nor the TUI had any, so this adds a values hint for every facet, with nothing to accept (`tab` still cycles the mode). Split's Facets pane has no room for a `removed` section and is unchanged.
3. `D` as the Sources cleanup key.
4. `enter` confirms the drop, as in the other modals. At launch, `enter` is the safe choice (export).
5. Default export folder: `~/Downloads/aigrep-removed`.
6. Settings now fills its box, so its top padding line is gone.
7. Spec and design disagree: the spec and ADR 0007 say `subagents = false` sessions leave the Index; the existing Settings text (and `query.rs`) say they stay in it. Left as is.

**Verified:** `node --check`; every gallery state drawn in both themes; scripted key presses through each new flow; the page run in headless Chromium with the artifact's own runtime (1280×800, 132×40 cells), new states looked at in dark and light, no page errors. The live file's hash equals the tested one.
**Not verified:** the page opened on claude.ai itself (needs the owner's sign-in).
**Seen, not changed:** in Sources, `↓` past the last harness breaks the prototype (it stops at row 21; there are 19).

- 2026-12-23: the maintainer confirmed the design in the artifact, at version `1798060452-3502`. That accepts the choices listed above as designed.
