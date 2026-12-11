# 18: Adapters: Cline and Kilo Code

**What to build:** Sessions from Cline's three stores and Kilo Code's current and legacy stores appear once each, and sessions Cline imported from other harnesses stay under both.

See the [aigrep v1 spec](../../aigrep/spec.md).

**Blocked by:** 05

**Status:** ready-for-agent

- [ ] A shared Cline-style tasks format module (used by Cline and Kilo's legacy store) and a shared opencode-database module (used by opencode and Kilo)
- [ ] Cline: editor globalStorage, `~/.cline/data/tasks`, and the SDK sessions store, deduplicated by id; only the SDK store resumes
- [ ] Imported sessions recorded with `imported_from`; both copies kept
- [ ] Kilo Code: the current SQLite store (resumable) and the legacy extension tasks (no resume)
- [ ] Store paths, formats and resume commands taken from the harness's research ticket in the aigrep map, verified on macOS, Linux and Windows paths
- [ ] Fixtures under a fake home (one folder per store generation, scrubbed) and an `insta` snapshot per adapter
- [ ] Covered by the read-only guard test; a Sources status and warnings for each
