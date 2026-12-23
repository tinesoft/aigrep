# 04: Guard rebuilds that would drop removed sessions

**What to build:** opening an Index of another format, or `aigrep index --rebuild`, no longer deletes the Index while it holds removed sessions unless the caller confirms (ADR 0007). The core reports the mismatch and the count; the CLI asks or refuses; an export writes the removed sessions as Markdown first.

See the [spec](../spec.md), "Rebuilds".

**Blocked by:** 03

**Status:** ready-for-agent

- [ ] `Index::open` reports a format mismatch with the old Index's removed count instead of deleting it; no removed sessions: rebuild silently as today
- [ ] A confirm path that rebuilds, and a refuse path that leaves the Index byte-identical
- [ ] `aigrep index --rebuild` and every headless command: ask on a terminal, `--yes` confirms, no terminal refuses with exit code non-zero and the message from the spec
- [ ] Export of every removed session to a folder: one Markdown file each, redacted, with front matter (`export.rs`)
- [ ] Reading the old Index: the columns counting and export read are stable across schema versions (add, never rename or drop); a comment next to `SCHEMA_VERSION` says so, and a test reads them from an Index with a bumped version
- [ ] Tests: bumped format + removed sessions refused and untouched; `--yes` rebuilds; none removed rebuilds silently

## Comments

- Open point raised while filing: the old Index can only be read if its schema still has what counting and export need. A ruleset-only change (the common case) keeps the schema. For a schema change, the maintainer must choose before this ticket is done: keep those columns stable across schema versions, or have the modal only report that removed sessions exist and say to export with the previous aigrep release.
- Decided by the maintainer: keep those columns stable across schema versions, so the export works after any format change.
