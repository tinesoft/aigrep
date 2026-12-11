# 16: Adapters: Copilot CLI, Grok Build, Qwen Code

**What to build:** Sessions from three full-support harnesses with JSONL stores appear in search and Sources.

See the [aigrep v1 spec](../../aigrep/spec.md).

**Blocked by:** 05

**Status:** ready-for-agent

- [ ] Copilot CLI: one folder per session (`events.jsonl` + `workspace.yaml`) under `COPILOT_HOME`
- [ ] Grok Build: `summary.json` + ACP `updates.jsonl` under `GROK_HOME`; layout marked provisional
- [ ] Qwen Code: JSONL per session under `~/.qwen/projects/*/chats/`, from-project resume
- [ ] Store paths, formats and resume commands taken from the harness's research ticket in the aigrep map, verified on macOS, Linux and Windows paths
- [ ] Fixtures under a fake home (one folder per store generation, scrubbed) and an `insta` snapshot per adapter
- [ ] Covered by the read-only guard test; a Sources status and warnings for each
