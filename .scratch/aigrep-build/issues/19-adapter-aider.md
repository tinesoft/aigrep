# 19: Adapter: Aider

**What to build:** Aider sessions from `.aider.chat.history.md` files under the configured project roots appear in search, one session per `# aider chat started at` block.

See the [aigrep v1 spec](../../aigrep/spec.md).

**Blocked by:** 05

**Status:** ready-for-agent

- [ ] Project roots read from config; discovery walks them
- [ ] Synthetic ids from the plan's model; `synthetic_id` set
- [ ] Resume restores the whole file, using `{source_path}`; from-project
- [ ] Markdown parsed into roles defensively
- [ ] Store paths, formats and resume commands taken from the harness's research ticket in the aigrep map, verified on macOS, Linux and Windows paths
- [ ] Fixtures under a fake home (one folder per store generation, scrubbed) and an `insta` snapshot per adapter
- [ ] Covered by the read-only guard test; a Sources status and warnings for each
