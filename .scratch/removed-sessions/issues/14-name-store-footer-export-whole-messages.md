# 14: Name the unreadable store, keep export in the footer, export whole tool messages

**What to build:** three improvements the maintainer decided when confirming ticket 12.

See the [spec](../spec.md), "Rebuilds" and "Surfaces".

**Blocked by:** 12, 13

**Status:** ready-for-agent

- [ ] The launch modal says which harnesses' stores can't be read, with the count of each (its `unread` row)
- [ ] The reader's footer on a removed session keeps `x export` as well as `esc back` at 132 columns
- [ ] The export before a rebuild (launch modal and command line) keeps whole tool messages, as the Index holds them and redacted; the ordinary export is unchanged
- [ ] The design artifact shows the first two, and the toast `still counting the removed sessions` (ticket 13), changed with the code as `docs/agents/design.md` says for a small change; `docs/design/` and `artifact-version` match it
- [ ] Spec and README updated where they describe the export
- [ ] Tests

## Comments
