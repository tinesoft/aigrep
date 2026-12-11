# 05: Codex CLI and opencode, and the read-only guarantee

**What to build:** Codex CLI and opencode sessions appear in search next to Claude Code, and a test proves aig never writes to any store. opencode is the first SQLite store, so this ticket adds the snapshot copy every SQLite adapter will use.

See the [aigrep v1 spec](../../aigrep/spec.md).

**Blocked by:** 03

**Status:** ready-for-agent

- [ ] Codex CLI adapter: rollouts under `CODEX_HOME`/`~/.codex` (sessions by date and archived), including `.jsonl.zst`
- [ ] opencode adapter: both database schema generations plus the legacy JSON storage, deduplicated newest first
- [ ] SQLite stores are read from a snapshot copy (`db`, `-wal`, `-shm`) the core makes under the data dir, only when the rescan key changed, deleted afterwards
- [ ] A parse error skips a record or a session, never the adapter; unknown schemas and unreadable stores become adapter warnings
- [ ] Fixtures and `insta` snapshots for both adapters
- [ ] Read-only guard test: copy every fixture, make it recursively read-only, run a full index through the real writer, assert the manifest (paths, sizes, mtimes, hashes) is unchanged and no file appeared; runs on Linux, macOS and Windows CI
