# 06: `read_session`

**What to build:** given a Session reference (from a search, for example), an agent can read that Session's Messages a page at a time, optionally filtered by Role, and can read around a Hit using its `msgIdx`.

See the [MCP server spec](../spec.md) and [ADR 0003](../../../docs/adr/0003-mcp-server-is-a-separate-rust-binary.md). Spec §3 (Session reference, Errors, Size limits), §4 `read_session`.

**Blocked by:** 04

**Status:** resolved

- [x] Input `session` (required), `offset` (Message index, default 0), `limit` (default 50, max 200), `role: string[]`
- [x] Output `{ indexedAt, indexing, session: CompactSession, messageCount, offset, truncated, messages: [{ msgIdx, role, ts, model, text, truncated }] }`
- [x] Each Message's `text` is capped at 4,000 characters, with `truncated: true` when cut
- [x] `msgIdx` matches the index `search_sessions` gives in its Hits
- [x] Text: a header (Harness, Project, branch, dates, `resume`), then one block per Message headed by its Role glyph and time, ending with "Messages N–M of T; call again with offset=…" when `truncated`
- [x] `isError` with a hint for a malformed or an unknown Session reference; no error contains transcript text
- [x] Never reveals redacted text
- [x] Tests: schema validation, text snapshot, paging, the 4,000-character cap, error cases, Redaction, read-only guard
- [x] Size limit on the perf corpus at max `limit`

**Notes:** besides `limit`, a page ends before 25,000 characters of Message text (its first
Message always fits), so a result at `limit: 200` stays within the §3 size limits; `truncated`
and the footer give the next `offset`. The text heads each Message `#<msgIdx> <glyph> <role>`,
and the footer's N–M are `msgIdx` values, so they match `offset`.
