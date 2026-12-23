# 03: Keep or delete removed sessions in the core, and prune from the CLI

**What to build:** the end-to-end core behaviour, with no TUI change. A rescan keeps removed sessions under `[index] removed = "keep"` (the default) and deletes them under `"delete"`. Each session knows whether it's removed; the `removed:yes|no` facet filters them; `aigrep index --prune` drops them; headless output carries `removed`.

See the [spec](../spec.md), "What counts as removed", "Setting", "Cleanup".

**Blocked by:** none

**Status:** ready-for-agent

- [ ] `[index] removed` in `config.rs`, default `keep`, round-trips through the TOML writer like the other settings
- [ ] Rescan: a gone store file, or a file that no longer emits a session, marks the session removed under `keep` and deletes it under `delete` (the removal paths in `index.rs` `delete_file` and the leftover loop in `write_file`)
- [ ] Removed only once every copy of the session is gone
- [ ] A changed session is rewritten as today; a removed session emitted again stops being removed
- [ ] Sessions dropped by the user's settings (`subagents = false`) leave the Index whatever `removed` says
- [ ] Switching to `delete` drops the already-kept ones at the next rescan
- [ ] `removed:yes|no` facet in `query.rs`; `removed` on `SessionSummary`; `reveal` returns `None` and no resume command for a removed session
- [ ] A core cleanup operation returning the count; `aigrep index --prune` asks on a terminal, `--yes` skips, no terminal without `--yes` refuses
- [ ] `RescanSummary` reports kept vs deleted; the CLI summary line shows both
- [ ] Headless search output carries `removed`
- [ ] Tests from the spec's "Testing Decisions" (core part)
- [ ] `SCHEMA_VERSION` bumped if the schema changes (the first rebuild happens before any session is kept, so nothing is lost)

## Comments
