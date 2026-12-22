# 09: `mode: semantic` in the MCP server

**What to build:** `search_sessions` accepts `mode: semantic`, advertises it only when the model is present, and the recall prompt tries it first; without the model, the agent is told to ask the user to run `aigrep index --semantic`.

See the [semantic search spec](../spec.md), "Surfaces", and the [MCP server spec](../../mcp-server/spec.md) §4.

**Blocked by:** 06, 07

**Status:** resolved

- [x] `mode` enum gains `semantic`; default stays `literal`
- [x] Tool description mentions semantic only when the model is present (checked at startup and on refresh)
- [x] Recall prompt tries semantic before fuzzy when present
- [x] Missing model: `isError` with the enable hint; the server never downloads
- [x] Missing vectors embedded before answering; `similarity` per Hit; size limits still hold
- [x] Inspector CLI e2e covers both states

## Comments

- The `mode` enum always lists `semantic`, so an agent trying it without the model gets the
  `isError` hint rather than a schema error; only the tool *description* (and the recall prompt)
  depend on the model being present.
- "Checked at startup and on refresh": the check runs at startup and on every tool call's refresh.
  A model installed while the server runs is offered after the next tool call; no
  `tools/list_changed` notification is sent (`ttl_ms: 0` already keeps clients from caching).
- With the model, the recall prompt searches `mode: semantic` first (its Hits include the literal
  ones) and falls back to fuzzy.
- The writer facade embeds and the reader searches, so each loads its own copy of the model.
- The Inspector e2e writes the tiny model's `manifest.json` itself, so it still needs only the
  `aigrep-mcp` binary.
