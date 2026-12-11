# 04: Full query language and headless CLI

**What to build:** Every query the plan describes works, in all three match modes, and the headless CLI exposes it to scripts: facets and their negation, `"phrase"`, `-term`, regex and fuzzy, short queries, relevance with the recency factor, `--json`, and `aig --file <path>`.

See the [aigrep v1 spec](../../aigrep/spec.md).

**Blocked by:** 01

**Status:** ready-for-agent

- [ ] The parser turns query text into typed tokens (facet key, valid value, invalid value or token, free text) and is tested as a pure function
- [ ] Literal: terms ANDed within one message, `"…"` exact phrase, `-term`/`-"phrase"` drops whole sessions
- [ ] Regex: the rest of the free text is one pattern, unknown `word:` tokens are regex text, trigram prefilter; fuzzy: one nucleo pattern
- [ ] Case-insensitive everywhere; `(?-i)` works in regex mode
- [ ] Queries under 3 characters fall back to a scan
- [ ] Facets `harness role after before project branch model` with comma lists and `-key:`; `project:` never matches a session with no project; `model:` matches any message's model
- [ ] Relevance = best hit score (bm25 / nucleo / hit count) × `0.5 + 0.5·2^(−age_days/30)`; groups ordered by hit count; relevance normalised to the best result
- [ ] Hit ranges computed in Rust for the current mode, on one code path
- [ ] CLI: `--harness --role --after --project --limit`, grouped plain text, `--json` (one redacted JSON line per hit), exit 2 with a stderr error on any invalid token, `--file <path>`, and `aig mcp` printing the v1.1 notice
