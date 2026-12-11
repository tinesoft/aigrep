# 17: Adapters: Vibe, Continue, Factory Droid

**What to build:** Sessions from Mistral Vibe, Continue and Factory Droid appear in search and Sources.

See the [aigrep v1 spec](../../aigrep/spec.md).

**Blocked by:** 05

**Status:** ready-for-agent

- [ ] Vibe: the 3.x chunked store and the 2.x legacy `messages.jsonl` under `VIBE_HOME`
- [ ] Continue: JSON per session under `CONTINUE_GLOBAL_DIR`; no resume, with its reason
- [ ] Factory Droid: JSONL per session plus the `.settings.json` sidecar for the model; experimental
- [ ] Store paths, formats and resume commands taken from the harness's research ticket in the aigrep map, verified on macOS, Linux and Windows paths
- [ ] Fixtures under a fake home (one folder per store generation, scrubbed) and an `insta` snapshot per adapter
- [ ] Covered by the read-only guard test; a Sources status and warnings for each
