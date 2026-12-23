# 08: Removed sessions in aigrep-mcp

**What to build:** tool results carry `removed`, give no resume command for a removed session, and accept the `removed:` facet. A server whose Index needs a guarded rebuild refuses, leaves it untouched, and answers tool calls with an error telling the agent to ask the user to run `aigrep`.

**Blocked by:** 03, 04

**Status:** resolved

- [x] `removed` in session results (`crates/aigrep-mcp/src/session.rs` and the tools)
- [x] No resume command for a removed session
- [x] Facet accepted, and described in the tool and prompt docs
- [x] Guarded rebuild: refuse, error message per the spec
- [x] Tests

## Comments

- Every compact session has `removed`; a removed one has `resume: null` and the reason in `resumeOff`, which the
  readable text shows as `no resume: removed · …`. That covers a removed subagent session whose parent can still
  be resumed. A subagent session whose parent is removed says `subagent · its parent session is removed`.
- `search_sessions` takes `removed: true|false`, and `removed:yes|no` in `text` as any query does.
- A refused Index is an `isError` result (`src/failure.rs`), no longer a protocol error, because some MCP hosts keep
  protocol errors from the model. One text for `AtStake::Removed` and one for `AtStake::Unreadable`; neither names
  `--rebuild` or `--yes`. While refused, each call tries once to open the Index; once settled, that call
  also rescans at once.
- `crates/aigrep-mcp/README.md` is left to ticket 09.
