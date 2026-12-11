# 21: Adapters: Zed, goose, Devin

**What to build:** Sessions from three SQLite-backed harnesses appear in search.

See the [aigrep v1 spec](../../aigrep/spec.md).

**Blocked by:** 05

**Status:** ready-for-agent

- [ ] Zed: `threads.db` with zstd JSON rows; project only where recorded; no resume, with its reason
- [ ] goose: `sessions.db` (OS-specific data dir) plus legacy JSONL duplicates, deduplicated; resume `goose session --resume --session-id {id}`
- [ ] Devin: the Devin CLI `sessions.db`; experimental; Cascade stores are not read
- [ ] Store paths, formats and resume commands taken from the harness's research ticket in the aigrep map, verified on macOS, Linux and Windows paths
- [ ] Fixtures under a fake home (one folder per store generation, scrubbed) and an `insta` snapshot per adapter
- [ ] Covered by the read-only guard test; a Sources status and warnings for each
