# 08: `recall` prompt

**What to build:** a user can invoke the `recall` prompt with a topic, and their agent searches past Sessions, reads the best ones around their Hits, summarises what was tried and decided with citations, and hands back `resume` commands for the user to run.

See the [MCP server spec](../spec.md) and [ADR 0003](../../../docs/adr/0003-mcp-server-is-a-separate-rust-binary.md). Spec §4 "Prompt `recall`".

**Blocked by:** 05, 06

**Status:** ready-for-agent

- [ ] `prompts/list` shows `recall` with arguments `topic` (required) and `project` (optional, `"."` for the current Project)
- [ ] `prompts/get` returns the four steps from the spec: search (fuzzy if the literal search finds nothing), read the top 1–3 Sessions around their Hits, summarise citing each reference and date, give each `resume` command and never run it
- [ ] `project` is passed through only when given
- [ ] Test: `prompts/get` snapshot with and without `project`
