# 06: Index settings: watch, subagents, location

**What to build:** the Index section, saved under `[index]`.
- **Watch stores live** starts or stops the watcher at once, and the Index block shows the watcher as off.
- **Include subagent sessions** hides subagent sessions when searching, in both the TUI and the headless CLI. The index is untouched, so turning it back on needs no rescan.
- **Index location** (data dir or cache dir) is read when the index is opened at start-up. A change shows the toast "index moves at next launch", and the old index is left where it is. While `AIGREP_HOME` is set, the row shows that it decides the location and can't be changed.
- **Harness sources** opens the Sources screen.

See the [Settings spec](../spec.md): stories 40–46 and 65.

**Blocked by:** 02 (Settings screen with theme and accent).

**Status:** ready-for-agent

- [ ] The rows write `watch`, `subagents` and `location` (`data`, `cache`).
- [ ] Watch off stops live updates in the same run, and the Index block says so. Watch on starts them again.
- [ ] Subagents off removes subagent sessions from results in the TUI and the headless CLI; on brings them back without a rescan.
- [ ] Changing the location shows the toast, and the next launch opens the index in the new place. With `AIGREP_HOME` set, the row is locked and says why.
- [ ] Stepping the harness sources row opens Sources.
- [ ] Harness tests (seam 2), a core test for the subagent filter (seam 1), and the v1 spec's story 91 and "Configuration and locations" updated.
