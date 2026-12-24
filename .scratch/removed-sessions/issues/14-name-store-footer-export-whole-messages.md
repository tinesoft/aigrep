# 14: Name the unreadable store, keep export in the footer, export whole tool messages

**What to build:** three improvements the maintainer decided when confirming ticket 12.

See the [spec](../spec.md), "Rebuilds" and "Surfaces".

**Blocked by:** 12, 13

**Status:** resolved

- [x] The launch modal says which harnesses' stores can't be read, with the count of each (its `unread` row)
- [x] The reader's footer on a removed session keeps `x export` as well as `esc back` at 132 columns
- [x] The export before a rebuild (launch modal and command line) keeps whole tool messages, as the Index holds them and redacted; the ordinary export is unchanged
- [x] The design artifact shows the first two, and the toast `still counting the removed sessions` (ticket 13), changed with the code as `docs/agents/design.md` says for a small change; `docs/design/` and `artifact-version` match it
- [x] Spec and README updated where they describe the export
- [x] Tests

## Comments

- **Launch modal:** the `unread` row has the harness chips with their counts (`+N more` when they don't fit), and under it
  `their stores can't be read now: fix that first to keep them` (for one session, `its store … to keep it`). Chips and text
  don't fit on one line, so the modal is one row taller than before. The core gives the counts as
  `DroppedSessions::unreadable_by_harness`.
- **Footer** at 132 columns: `n/N next/prev hit · j/k scroll · c copy code · x export · esc back`. When less fits, `x` and
  `esc` are the last to go.
- **Export before a rebuild:** a tool message is written whole, in a fence longer than any inside it (one line without
  backticks stays inline). A file the index stores for it that its text doesn't name is listed above it. After a message the
  index cut at 64 KB: `*… truncated · the index holds only the start of this message*`. A fence a user or agent message
  leaves open is closed. `messages.truncated`, there since schema 4, joins the columns that stay stable.
- **Design:** version `1798078277-6421` (over `1798077746-d5ee`), only `project/Main.dc.html`; the local copy has the live
  file's hash. New gallery entry "Settings · still counting · toast"; the other two are under "Launch · a store can't be
  read" and "Removed session · transcript". Checked with `node --check` and by drawing every screen in Node in both themes;
  not opened on claude.ai.
