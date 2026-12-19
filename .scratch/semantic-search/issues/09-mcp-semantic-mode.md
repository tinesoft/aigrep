# 09: `mode: semantic` in the MCP server

**What to build:** `search_sessions` accepts `mode: semantic`, advertises it only when the model is present, and the recall prompt tries it first; without the model, the agent is told to ask the user to run `aigrep index --semantic`.

See the [semantic search spec](../spec.md), "Surfaces", and the [MCP server spec](../../mcp-server/spec.md) §4.

**Blocked by:** 06, 07

**Status:** ready-for-agent

- [ ] `mode` enum gains `semantic`; default stays `literal`
- [ ] Tool description mentions semantic only when the model is present (checked at startup and on refresh)
- [ ] Recall prompt tries semantic before fuzzy when present
- [ ] Missing model: `isError` with the enable hint; the server never downloads
- [ ] Missing vectors embedded before answering; `similarity` per Hit; size limits still hold
- [ ] Inspector CLI e2e covers both states
