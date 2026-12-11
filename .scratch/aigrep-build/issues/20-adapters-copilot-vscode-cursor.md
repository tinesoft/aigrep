# 20: Adapters: Copilot VS Code and Cursor

**What to build:** Sessions from the VS Code-family stores appear in search.

See the [aigrep v1 spec](../../aigrep/spec.md).

**Blocked by:** 05

**Status:** ready-for-agent

- [ ] Copilot VS Code: `workspaceStorage/*/chatSessions` (replaying the change log since 1.109, plain JSON before), plus global empty-window and transferred sessions; no resume, with its reason
- [ ] Cursor: agent transcripts under `~/.cursor/projects`, enriched from `state.vscdb` and `workspaceStorage`, plus the CLI `store.db`; only CLI sessions resume
- [ ] `state.vscdb` read through the snapshot copy
- [ ] Store paths, formats and resume commands taken from the harness's research ticket in the aigrep map, verified on macOS, Linux and Windows paths
- [ ] Fixtures under a fake home (one folder per store generation, scrubbed) and an `insta` snapshot per adapter
- [ ] Covered by the read-only guard test; a Sources status and warnings for each
