# 10: Count vanished sessions in the rebuild guard, and narrow `--yes` for `--semantic`

**What to build:** two changes the maintainer decided after ticket 04.

1. A rebuild also asks (or refuses) for sessions whose store file disappeared after the last rescan. They aren't marked removed yet, but a rebuild can't bring them back either.
2. In `aigrep index --semantic --yes`, `--yes` confirms the model download only, never dropping removed sessions.

See the [spec](../spec.md), "Rebuilds", and ticket 04's Comments.

**Blocked by:** 04

**Status:** resolved

- [x] The guard's count covers sessions whose every store file is gone, as well as those marked removed; the export writes them too, and the per-harness counts agree
- [x] A session with another copy still in a store is not counted
- [x] `aigrep index --semantic --yes` without `--rebuild` or `--prune` refuses a rebuild that would drop removed sessions, leaving the Index untouched; the message says how to confirm
- [x] The help text, the spec and ADR 0007 say so
- [x] Tests

## Comments

- One definition, `Holdings::sort` in the core's `rebuild.rs`, feeds the guard's count, `Aigrep::describe_removed` (the
  launch modal) and the export. No public signature changed.
- A gone store file isn't enough: harnesses also move sessions (Codex archives them, others migrate to a database). For
  the harnesses with a gone file only, aigrep reads the store files that are new or changed since the last rescan, and
  a session found there isn't counted.
- Indexes of schema 4 (the first released) to 6 count and export vanished sessions too, so the first upgrade can ask.
  Now stable as well: `sessions.visible`, `sessions.source_path` and `store_files` (`harness`, `path`, `mtime`, `size`).
  A damaged Index of those schemas is refused, where it was replaced silently.
- Under `removed = "delete"` vanished sessions aren't counted or exported, as the next rescan would drop them without
  asking. Sessions already marked removed still are, as before.
- Not counted in an Index of another format: a session cut from a store file that still exists (one deleted from a
  SQLite store, for example), until a rescan marks it. `index --rebuild` on the current format rescans, so it finds
  those, unless the Index already marks another session removed.
- `index --semantic --yes` asks on a terminal, and without one refuses and says to add `--rebuild --yes`.
  `--semantic --rebuild --yes` agrees to both, `--prune` conflicts with either, and `--no-semantic --yes` still
  confirms a rebuild, having nothing else to confirm.
- The CLI suggests the launch modal's export folder, `~/Downloads/aigrep-removed` (`EXPORT_DIR`).
