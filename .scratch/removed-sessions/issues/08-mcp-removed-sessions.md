# 08: Removed sessions in aigrep-mcp

**What to build:** tool results carry `removed`, give no resume command for a removed session, and accept the `removed:` facet. A server whose Index needs a guarded rebuild refuses, leaves it untouched, and answers tool calls with an error telling the agent to ask the user to run `aigrep`.

**Blocked by:** 03, 04

**Status:** ready-for-agent

- [ ] `removed` in session results (`crates/aigrep-mcp/src/session.rs` and the tools)
- [ ] No resume command for a removed session
- [ ] Facet accepted, and described in the tool and prompt docs
- [ ] Guarded rebuild: refuse, error message per the spec
- [ ] Tests

## Comments
