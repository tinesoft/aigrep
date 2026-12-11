# 21: Adapters: Zed, goose, Devin

**What to build:** Sessions from three SQLite-backed harnesses appear in search.

See the [aigrep v1 spec](../../aigrep/spec.md).

**Blocked by:** 05

**Status:** resolved

- [x] Zed: `threads.db` with zstd JSON rows; project only where recorded; no resume, with its reason
- [x] goose: `sessions.db` (OS-specific data dir) plus legacy JSONL duplicates, deduplicated; resume `goose session --resume --session-id {id}`
- [x] Devin: the Devin CLI `sessions.db`; experimental; Cascade stores are not read
- [x] Store paths, formats and resume commands taken from the harness's research ticket in the aigrep map, verified on macOS, Linux and Windows paths
- [x] Fixtures under a fake home (one folder per store generation, scrubbed) and an `insta` snapshot per adapter
- [x] Covered by the read-only guard test; a Sources status and warnings for each
