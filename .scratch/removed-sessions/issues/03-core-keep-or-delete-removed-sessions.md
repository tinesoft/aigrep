# 03: Keep or delete removed sessions in the core, and prune from the CLI

**What to build:** the end-to-end core behaviour, with no TUI change. A rescan keeps removed sessions under `[index] removed = "keep"` (the default) and deletes them under `"delete"`. Each session knows whether it's removed; the `removed:yes|no` facet filters them; `aigrep index --prune` drops them; headless output carries `removed`.

See the [spec](../spec.md), "What counts as removed", "Setting", "Cleanup".

**Blocked by:** none

**Status:** resolved

- [x] `[index] removed` in `config.rs`, default `keep`, round-trips through the TOML writer like the other settings
- [x] Rescan: a gone store file, or a file that no longer emits a session, marks the session removed under `keep` and deletes it under `delete` (the removal paths in `index.rs` `delete_file` and the leftover loop in `write_file`)
- [x] Removed only once every copy of the session is gone
- [x] A changed session is rewritten as today; a removed session emitted again stops being removed
- [x] Sessions a setting excludes from indexing (`project_roots`) leave the Index whatever `removed` says; `subagents = false` only hides at query time and never removes or deletes a session
- [x] Switching to `delete` drops the already-kept ones at the next rescan
- [x] `removed:yes|no` facet in `query.rs`; `removed` on `SessionSummary`; `reveal` returns `None` and no resume command for a removed session
- [x] A core cleanup operation returning the count; `aigrep index --prune` asks on a terminal, `--yes` skips, no terminal without `--yes` refuses
- [x] `RescanSummary` reports kept vs deleted; the CLI summary line shows both
- [x] Headless search output carries `removed`
- [x] Tests from the spec's "Testing Decisions" (core part)
- [x] `SCHEMA_VERSION` bumped if the schema changes (the first rebuild happens before any session is kept, so nothing is lost)

## Comments

- Core API: `config::Removed` (`Keep`, `Delete`) at `Config.index.removed`, read by the core at each rescan;
  `Aigrep::removed_count()`, `Aigrep::prune_removed()` (returns the count); `SessionSummary::removed`;
  `Resume::of` gives `Off("removed · its harness no longer keeps it")` (placeholder copy until the design is
  synced); `Aigrep::reveal` gives `None`.
- `RescanSummary`: `sessions_removed` is now `sessions_kept` and `sessions_deleted`. `kept_sessions_deleted` counts
  the removed sessions earlier rescans had kept, dropped because the setting is now `delete` (for ticket 06's toast).
- Schema 7: `sessions.removed` (0/1) is what ticket 04 counts and exports by. A removed session has exactly one row
  and it is the `visible` one. `store_files.gone` marks a file row kept only for its removed sessions; Sources and
  the stats leave it out.
- `subagents = false` only hides at query time, as before (`.scratch/settings/spec.md`); the first version of the
  spec said it dropped sessions. Corrected there and in ADR 0007.
- `aigrep index --yes` needs `--prune` or `--semantic` (the `asks` argument group): ticket 04 adds `rebuild` to it.
- `Aigrep::rebuild` still drops removed sessions without asking, until ticket 04.
