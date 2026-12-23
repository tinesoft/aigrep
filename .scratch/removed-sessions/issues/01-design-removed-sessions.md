# 01: Design removed sessions in the artifact

**What to build:** the design artifact shows every state removed sessions add, so the maintainer can confirm the copy and layout before any UI code. This is the design ticket of `docs/agents/design.md` ("Changing the design first"): steps 1–3, ending at the publish, then `Status: ready-for-human`.

See the [removed sessions spec](../spec.md), "Surfaces", "Setting", "Cleanup" and "Rebuilds".

**Blocked by:** none

**Status:** ready-for-agent

- [ ] Results and reader: the removed mark (glyph, colour, copy), shown at least once in the sample data
- [ ] Resume and reveal off on a removed session, with the one-line reason (toast or hint)
- [ ] Query: `removed:yes|no` in facet completion and help
- [ ] Settings › Index: a `removed` row (keep / delete) with its help text, and `removed = "keep"` in the TOML preview
- [ ] Switching to `delete`: the confirmation modal with the count
- [ ] Sources screen: the removed count and the cleanup action with its confirmation; command palette entry
- [ ] Toast after a `config.toml` edit to `delete` dropped sessions
- [ ] Launch modal: "Index format changed · rebuilding drops N removed sessions", export / rebuild / quit, and the export folder prompt; a gallery entry for it
- [ ] Start screen Index block: the removed count, if the design wants it there
- [ ] Script checked with `node --check`; published; version noted below
- [ ] Confirmed by the maintainer in the artifact

## Comments
