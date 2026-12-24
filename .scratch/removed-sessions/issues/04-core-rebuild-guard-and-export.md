# 04: Guard rebuilds that would drop removed sessions

**What to build:** opening an Index of another format, or `aigrep index --rebuild`, no longer deletes the Index while it holds removed sessions unless the caller confirms (ADR 0007). The core reports the mismatch and the count; the CLI asks or refuses; an export writes the removed sessions as Markdown first.

See the [spec](../spec.md), "Rebuilds".

**Blocked by:** 03

**Status:** resolved

- [x] `Index::open` reports a format mismatch with the old Index's removed count instead of deleting it; no removed sessions: rebuild silently as today
- [x] A confirm path that rebuilds, and a refuse path that leaves the Index byte-identical
- [x] `aigrep index --rebuild` and every headless command: ask on a terminal, `--yes` confirms, no terminal refuses with exit code non-zero and the message from the spec
- [x] Export of every removed session to a folder: one Markdown file each, redacted, with front matter (`export.rs`)
- [x] Reading the old Index: the columns counting and export read are stable across schema versions (add, never rename or drop); a comment next to `SCHEMA_VERSION` says so, and a test reads them from an Index with a bumped version
- [x] Tests: bumped format + removed sessions refused and untouched; `--yes` rebuilds; none removed rebuilds silently

## Comments

- Open point raised while filing: the old Index can only be read if its schema still has what counting and export need. A ruleset-only change (the common case) keeps the schema. For a schema change, the maintainer must choose before this ticket is done: keep those columns stable across schema versions, or have the modal only report that removed sessions exist and say to export with the previous aigrep release.
- Decided by the maintainer: keep those columns stable across schema versions, so the export works after any format change.
- Core API for 07 and 08: `Aigrep::open` gives `Err(Error::WouldDropRemoved(at_stake))` and leaves the Index
  byte-identical. `AtStake::Removed(n)` can be exported; `AtStake::Unreadable(why)` is a damaged Index, with nothing
  to export. `Aigrep::export_removed(&env, &dir)` returns the files written, and works on the refused Index.
  `Aigrep::open_dropping_removed(env)` is the confirmed rebuild (07); it opens an Index of the current format as it is,
  in case another aigrep rebuilt it meanwhile, and then `state()` is `Existing`.
- For an open Index: `Aigrep::check_rebuild()`, `rebuild()` (refuses) and `rebuild_dropping_removed()`.
- Until 07 the TUI exits before drawing, and until 08 a tool call fails, both with the error's own text, which points
  to `aigrep index --rebuild`. Both keep refusing on each try; `aigrep-mcp` recovers without a restart once the Index is rebuilt.
- The old Index is read in place through SQLite's `immutable` mode when it has no WAL, else (and always for the export)
  from a snapshot copy, because even a read-only connection writes its `-wal` and `-shm`.
- `aigrep index --yes` no longer needs `--prune` or `--semantic`: any `index` can need the guarded rebuild. So
  `index --semantic --yes` confirms the rebuild as well as the download.
- A file that isn't SQLite is no longer replaced silently: it may be a damaged Index. An empty one still is.
