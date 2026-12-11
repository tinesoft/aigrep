# 22: Adapters: Antigravity and Kiro

**What to build:** Sessions from Antigravity's three roots and Kiro's four store generations appear in search; encrypted files are counted, never decrypted.

See the [aigrep v1 spec](../../aigrep/spec.md).

**Blocked by:** 05

**Status:** resolved

- [x] Antigravity: readable transcripts first, the SQLite + protobuf store second; legacy `.pb` reported as an `Encrypted` warning; CLI sessions resume
- [x] Kiro: V3 sessions, CLI 2.x files, CLI SQLite, IDE globalStorage, as one adapter; CLI sessions resume, IDE sessions don't
- [x] Protobuf decoded only for the unencrypted store
- [x] Store paths, formats and resume commands taken from the harness's research ticket in the aigrep map, verified on macOS, Linux and Windows paths
- [x] Fixtures under a fake home (one folder per store generation, scrubbed) and an `insta` snapshot per adapter
- [x] Covered by the read-only guard test; a Sources status and warnings for each
