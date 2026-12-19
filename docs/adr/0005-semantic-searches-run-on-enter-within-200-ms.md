# Semantic searches run on Enter within 200 ms

ADR 0002 makes every TUI search finish in under 50 ms because results update as the user types.
Semantic mode can't promise that: it runs the Semantic model on the Query (about 5–20 ms) before a
nearest-neighbour search whose cost grows with the Index. In the TUI, a semantic search therefore
runs on Enter or after a pause of about 300 ms in typing, with a 200 ms target, instead of on every
keystroke. The other match modes keep ADR 0002's budget and caps.

## Consequences

Don't "fix" semantic mode back to search-as-you-type without re-running the perf budgets on the 5k
corpus. Headless and MCP semantic searches have no time cap, as ADR 0002 already says for headless
queries.
