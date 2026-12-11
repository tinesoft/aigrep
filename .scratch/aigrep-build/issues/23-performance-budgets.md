# 23: Performance budgets

**What to build:** Search stays under 50 ms on 5,000 sessions and warm startup under 150 ms, and tests keep it that way.

See the [aigrep v1 spec](../../aigrep/spec.md).

**Blocked by:** 04, 08

**Status:** ready-for-agent

- [ ] A generated 5k-session fixture
- [ ] Tests measuring search and warm startup against the budgets, run in CI (with a tolerance for slow runners)
- [ ] Redaction throughput measured during indexing
