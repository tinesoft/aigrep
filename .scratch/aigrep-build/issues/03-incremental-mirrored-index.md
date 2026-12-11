# 03: Incremental index that mirrors the stores

**What to build:** A second run reindexes only what changed, and the index follows the stores: deleted sessions disappear, sessions kept in several stores of one harness show once, and an old index format is rebuilt automatically. `aig index` runs one incremental rescan and exits; `aig index --rebuild` rebuilds from scratch.

See the [aigrep v1 spec](../../aigrep/spec.md).

**Blocked by:** 01

**Status:** ready-for-agent

- [ ] Store files are rescan units keyed on (path, mtime, size); an unchanged file is not re-read
- [ ] When a file changes, only sessions whose content hash changed are rewritten
- [ ] A deleted store file, or a session a file no longer emits, is removed from the index
- [ ] Every duplicate copy is kept; after each batch the highest-priority surviving copy is marked visible and queries see only visible copies
- [ ] One writer thread with batched commits (~250 ms or 500 sessions) emitting `IndexProgress { done, total, harness }`
- [ ] `PRAGMA user_version` mismatch deletes and rebuilds the index; never migrates
- [ ] `aig index`, `aig index --rebuild`, and `aig index --semantic` printing the v1.1 notice
- [ ] Message text is capped at 64 KB in the index
