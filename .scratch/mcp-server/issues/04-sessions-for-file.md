# 04: `sessions_for_file`

**What to build:** an agent can ask which Sessions touched a file and gets them newest first, as `aigrep --file` lists them. This ticket also brings in the shared pieces every list tool uses: the Compact Session, the `"<harness code>:<session id>"` Session reference, the `resume` text, path resolution and paging.

See the [MCP server spec](../spec.md) and [ADR 0003](../../../docs/adr/0003-mcp-server-is-a-separate-rust-binary.md). Spec §3 (Session reference, Compact Session, Paths, Size limits), §4 `sessions_for_file`.

**Blocked by:** 02

**Status:** ready-for-agent

- [ ] Input `path` (required), `limit` (default 20, max 100), `offset`
- [ ] Output `{ indexedAt, indexing, path, total, offset, truncated, sessions: CompactSession[] }`, newest first; `path` comes back resolved
- [ ] Compact Session has every field in spec §3, including `kind`/`parent`, and `resume` or `null` with `resumeOff`; a Subagent session's `resume` resumes its parent
- [ ] Session references print as `<code>:<id>`, synthetic ids included
- [ ] Relative paths resolve against the server's current directory, `~` expands, absolute paths are taken as given
- [ ] Text: one line per Session, ending with "N more: call again with offset=…" when `truncated`
- [ ] Tests: schema validation, text snapshot, paging and `truncated`, read-only guard
- [ ] Size limit: at max `limit` on the perf corpus, text stays under 40,000 characters and the whole result under 150,000
