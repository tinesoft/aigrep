# 10: Docs and the network promise

**What to build:** the README, the v1 spec and the MCP spec describe semantic search as shipped, and the network promise reads: aigrep never uses the network, except when you run `aigrep index --semantic` and confirm the model download.

See the [semantic search spec](../spec.md) and [ADR 0004](../../../docs/adr/0004-semantic-search-downloads-its-model-on-explicit-request.md).

**Blocked by:** 05, 08, 09

**Status:** resolved

- [x] README: "Safe by default" bullet with the exception; a Semantic search section (opt-in, both models, sizes, offline `--semantic-model <path>`, `--no-semantic`); no "planned for v1.1"
- [x] MCP README section documents `mode: semantic`
- [x] `aigrep --help` texts drop "coming in v1.1"
- [x] The v1 and MCP specs point to this spec where they mention the stub
- [x] `GLOSSARY.md`: the **Match mode** entry no longer says "semantic (planned)"

## Comments

- README: the "Safe by default" bullet carries the network exception; a new "Semantic search" section
  under Usage (opt-in, both models with sizes, `--semantic-model <path>` offline, `--yes`,
  `--no-semantic`, proxies, where the model lives); `tab` row and the Features bullet list semantic.
- `aigrep --help` already said nothing of v1.1 (ticket 05); `help_describes_semantic_search_as_shipped`
  in `crates/aigrep/tests/cli.rs` guards it.
- The MCP README section was written by ticket 09; it already documents `mode: semantic`.
- The binary growth is about 1.5 MB xz (0.80 MB candle, 0.65 MB ureq + rustls): the semantic spec
  and README say so. ADR 0006 still says "about 1.2 MB": it records the estimate at decision time
  and is left as is.
- The real download isn't verified until ticket 11 uploads the `semantic-models-v1` assets; the
  README links that release.
