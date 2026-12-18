# 05: `search_sessions`

**What to build:** an agent can search the Index with the same `Query` the TUI builds (free text in literal, regex or fuzzy mode plus Facets) and gets ranked Sessions with their best Hits and a `resume` command for each.

See the [MCP server spec](../spec.md) and [ADR 0003](../../../docs/adr/0003-mcp-server-is-a-separate-rust-binary.md). Spec §3 (Errors, Size limits), §4 `search_sessions`. Never capped, per ADR 0002.

**Blocked by:** 04

**Status:** ready-for-agent

- [ ] All inputs from spec §4 (text, mode, harness, role, after, before, project incl. `"."`, branch, model, sort, limit default 10 max 50, offset, hitsPerSession default 3 max 10), combined with AND into one `Query`
- [ ] With neither `after` nor `before`, the config's default `after:` window applies
- [ ] Output `{ indexedAt, indexing, total, offset, truncated, sessions: [{ CompactSession, relevance, hitCount, hits: [{ msgIdx, role, ts, model, text, ranges }] }] }`
- [ ] A Hit's `text` is the Message cut to 600 characters around the first match, with `…` marking a cut; `ranges` are character offsets into that cut text
- [ ] Text: one block per Session as in the spec example, with the "N more" footer when `truncated`
- [ ] `isError` with a hint for: an invalid regex, `before` earlier than `after`, an unknown Harness code (listing the valid ones); no error contains transcript text
- [ ] Tests: schema validation, text snapshots, paging, each error case, the 600-character cut, Redaction (a fixture secret never appears), read-only guard
- [ ] Size limit on the perf corpus at max `limit` and `hitsPerSession`
