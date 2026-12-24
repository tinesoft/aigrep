# 06: Removed setting and cleanup in the TUI

**What to build:** the Settings `removed` row with its confirmation when switching to `delete`; the cleanup action in Sources and the command palette with its confirmation; the toast after a `config.toml` edit dropped sessions. As synced in ticket 02.

**Blocked by:** 02, 03

**Status:** resolved

- [x] Settings › Index `removed` row; switching to `delete` confirms with the count
- [x] Sources cleanup action and palette entry, confirmed, toast with the count after
- [x] Toast when a rescan applied a hand-edited `removed = "delete"`
- [x] TUI harness tests

## Comments

- `app/cleanup.rs` holds the flow for all three entry points: `D` in Sources, the palette and the `removed` row
  (`Modal::Cleanup { setting }`). `ui::modals::removed_chips` draws the per-harness counts; ticket 07 can reuse it.
- Core: `Indexer::prune_removed()` and `IndexEvent::Pruned`, so the cleanup runs on the thread that owns the write
  connection, after any rescan in progress. The toast adds up what a rescan dropped meanwhile and what the cleanup did.
- `config.toml` decides `[index] removed`: the App reads it back after each rescan and before each save, and writes
  it only on a confirmed switch. Without that, saving a search would have undone a hand edit, and an App holding a
  stale `delete` would have dropped sessions the user had just chosen to keep.
- Copy the design doesn't have: `removed stays "delete" · each rescan drops newly removed sessions too.` (a cleanup
  while the setting is already `delete`), the toast `couldn't drop the removed sessions · <error>`, and `+N more`
  when the harness chips don't fit. The count in Sources' title bar is left out when it doesn't fit beside the title.
