# 05: Download the model on explicit request

**What to build:** `aigrep index --semantic` states the model, size and host, asks, downloads, verifies and installs it, then embeds the Index. `--semantic-model multilingual` picks the other model, `--no-semantic` removes everything, and nothing else in aigrep can reach the network.

See the [semantic search spec](../spec.md), "Model and runtime", "Surfaces", and [ADR 0004](../../../docs/adr/0004-semantic-search-downloads-its-model-on-explicit-request.md).

**Blocked by:** 03, 04

**Status:** ready-for-agent

- [ ] Prompt names model, size and host; `--yes` for scripts; no TTY and no `--yes` refuses
- [ ] `ureq` + rustls; follows the GitHub redirect; temp file, sha256 check, atomic move; a bad checksum keeps nothing
- [ ] Model kept in the data dir even with `[index] location = "cache"`
- [ ] English by default; `--semantic-model multilingual`; switching deletes the old model and every vector
- [ ] A newer pinned model is announced and asks again; never fetched silently
- [ ] `--no-semantic` deletes model and vectors; `--rebuild` keeps semantic on and recomputes without downloading
- [ ] Tests against a local HTTP server (good, corrupt, redirect); a test runs every other command with networking denied
