# 01: Design the semantic mode in the artifact

**What to build:** the design artifact shows every state semantic search adds, so the maintainer can confirm the copy and layout before any UI code. This is the design ticket of `docs/agents/design.md` ("Changing the design first"): steps 1–3, ending at the publish.

See the [semantic search spec](../spec.md), "Surfaces" and "Coverage and speed".

**Blocked by:** none

**Status:** resolved

- [x] Query bar: semantic selectable once enabled; `≤200 hits` count; "search on enter" hint while typing in semantic mode
- [x] Query bar and toast when semantic is off keep the `aigrep index --semantic` hint (no "coming in v1.1")
- [x] Status bar: Semantic coverage while catching up (`semantic 82%`), and the "partial" marker
- [x] Start screen Index block: model, coverage, disk size (on), or the enable hint (off)
- [x] Settings: `match mode` row offers semantic, and a Semantic row with model, coverage and size
- [x] Updated in the artifact (version `1797686149-679a`), script checked with `node --check`
- [x] Confirmed by the maintainer in the artifact (version `1797714074-e0ef`, no hand edits). The agent did not check it by eye at 132×40 or in both themes.

## Comments

- The first pass, on artifact version `1797686149-679a`:
  - A gallery entry, **Semantic search · catching up**, shows the Results layout in semantic mode at 82% coverage.
  - Settings › Index has a **semantic search** row. In the prototype only, ←→ on it cycles off → catching up → on, so every state can be seen.
  - Off: the mode is greyed out, and clicking it gives the toast "semantic search is off · enable with aigrep index --semantic".
  - Catching up: `hits · partial` in warn, the query box inset `semantic · english · 82% covered`, the status bar `97% · semantic 82%` with a shorter index bar, and the Index block `⠋ english · 82%`.
  - On: the Index block shows `english · 77 MB`.
  - While typing in semantic mode, the inset reads "enter search (or pause) · …".
  - The `match mode` setting offers semantic once it's on.
  - The local `docs/design/` copy is unchanged until ticket 02.
