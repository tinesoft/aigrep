# 10: Docs and the network promise

**What to build:** the README, the v1 spec and the MCP spec describe semantic search as shipped, and the network promise reads: aigrep never uses the network, except when you run `aigrep index --semantic` and confirm the model download.

See the [semantic search spec](../spec.md) and [ADR 0004](../../../docs/adr/0004-semantic-search-downloads-its-model-on-explicit-request.md).

**Blocked by:** 05, 08, 09

**Status:** ready-for-agent

- [ ] README: "Safe by default" bullet with the exception; a Semantic search section (opt-in, both models, sizes, offline `--semantic-model <path>`, `--no-semantic`); no "planned for v1.1"
- [ ] MCP README section documents `mode: semantic`
- [ ] `aigrep --help` texts drop "coming in v1.1"
- [ ] The v1 and MCP specs point to this spec where they mention the stub
- [ ] `GLOSSARY.md`: the **Match mode** entry no longer says "semantic (planned)"
