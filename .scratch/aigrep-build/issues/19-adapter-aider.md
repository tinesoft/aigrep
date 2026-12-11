# 19: Adapter: Aider

**What to build:** Aider sessions from `.aider.chat.history.md` files under the configured project roots appear in search, one session per `# aider chat started at` block.

See the [aigrep v1 spec](../../aigrep/spec.md).

**Blocked by:** 05

**Status:** resolved

- [x] Project roots read from config; discovery walks them
- [x] Synthetic ids from the plan's model; `synthetic_id` set
- [x] Resume restores the whole file, using `{source_path}`; from-project
- [x] Markdown parsed into roles defensively
- [x] Store paths, formats and resume commands taken from the harness's research ticket in the aigrep map, verified on macOS, Linux and Windows paths
- [x] Fixtures under a fake home (one folder per store generation, scrubbed) and an `insta` snapshot per adapter
- [x] Covered by the read-only guard test; a Sources status and warnings for each
