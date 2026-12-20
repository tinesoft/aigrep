# 03: Walking skeleton: semantic search from a local model file

**What to build:** `aigrep index --semantic --semantic-model <path>` loads a model from disk with candle, gives every user and agent Message a vector, and `aigrep --mode semantic "<query>"` prints Hits ranked by similarity alone. No download, no TUI, no blending, no chunking yet: one thin path through core and the CLI.

See the [semantic search spec](../spec.md), "Model and runtime", "What gets a vector", and [ADR 0006](../../../docs/adr/0006-semantic-search-runs-on-candle-over-int8-vectors-in-sqlite.md).

**Blocked by:** none

**Status:** ready-for-agent

- [ ] `MatchMode::Semantic` in core; `ALL` keeps `tab` order; CLI `--mode semantic`
- [ ] candle 0.11 + `tokenizers` (check 1.0 vs 0.23) build on Rust 1.88 for all five targets in CI; binary growth measured and noted (expect ~1.2 MB xz)
- [ ] Model loaded from `<data dir>/semantic/<model id>/` with a manifest (id, files, sha256, threshold, dims); `--semantic-model <path>` copies a verified file there
- [ ] Only redacted user and agent Messages are embedded; a Message longer than 512 tokens is embedded from its first 512 tokens only (chunking is ticket 12)
- [ ] int8 vectors per chunk in the SQLite Index, tagged with the model id, removed with their Session
- [ ] `--mode semantic` without a model exits 2 with the enable hint
- [ ] A few-KB test model in fixtures; tests never download; a fixture secret never reaches what the Semantic model is given
- [ ] Until ticket 05, `index --semantic` without `--semantic-model <path>` prints a clear message that only a local model file is supported yet (replacing the "coming in v1.1" notice)
- [ ] Until ticket 08, the TUI still treats semantic as off: `tab` doesn't reach it, and it stays greyed with the enable hint
