# 05: `search_sessions`

**What to build:** an agent can search the Index with the same `Query` the TUI builds (free text in literal, regex or fuzzy mode plus Facets) and gets ranked Sessions with their best Hits and a `resume` command for each.

See the [MCP server spec](../spec.md) and [ADR 0003](../../../docs/adr/0003-mcp-server-is-a-separate-rust-binary.md). Spec §3 (Errors, Size limits), §4 `search_sessions`. Never capped, per ADR 0002.

**Blocked by:** 04

**Status:** resolved

- [x] All inputs from spec §4 (text, mode, harness, role, after, before, project incl. `"."`, branch, model, sort, limit default 10 max 50, offset, hitsPerSession default 3 max 10), combined with AND into one `Query`
- [x] With neither `after` nor `before`, the config's default `after:` window applies
- [x] Output `{ indexedAt, indexing, total, offset, truncated, sessions: [{ CompactSession, relevance, hitCount, hits: [{ msgIdx, role, ts, model, text, ranges }] }] }`
- [x] A Hit's `text` is the Message cut to 600 characters around the first match, with `…` marking a cut; `ranges` are character offsets into that cut text
- [x] Text: one block per Session as in the spec example, with the "N more" footer when `truncated`
- [x] `isError` with a hint for: an invalid regex, `before` earlier than `after`, an unknown Harness code (listing the valid ones); no error contains transcript text
- [x] Tests: schema validation, text snapshots, paging, each error case, the 600-character cut, Redaction (a fixture secret never appears), read-only guard
- [x] Size limit on the perf corpus at max `limit` and `hitsPerSession`

**Note:** a full page (50 Sessions × 10 Hits) cannot hold 600 characters per Hit within the
150,000-character limit. A Hit keeps 600 characters while the page holds at most 50 Hits (the
default page has 30), then shares a 30,000-character budget, down to 60 each. The readable text
shows 120 characters per Hit line, shrinking the same way down to 30. The size-limit test
searches `the`, which hits nearly every Message.
