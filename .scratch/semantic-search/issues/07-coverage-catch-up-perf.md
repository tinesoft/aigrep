# 07: Semantic coverage, catch-up and the 200 ms budget

**What to build:** the first `index --semantic` shows progress and survives Ctrl-C; headless searches embed what's missing before answering; Semantic coverage is computed and exposed; the TUI-side search fits 200 ms on the perf corpus.

See the [semantic search spec](../spec.md), "Coverage and speed", and [ADR 0005](../../../docs/adr/0005-semantic-searches-run-on-enter-within-200-ms.md).

**Blocked by:** 03

**Status:** ready-for-agent

- [ ] Foreground run on all cores; stderr progress (coverage %, Messages done, time remaining); batches committed so Ctrl-C keeps the work and the next run continues
- [ ] Headless `--mode semantic` embeds Messages without vectors first (progress on stderr, stdout clean)
- [ ] Core exposes Semantic coverage, model id and bytes; `sources --json` gains `semantic: { model, coverage, bytes } | null`
- [ ] A background embedder API that runs on a bounded thread pool at low priority, for the TUI watcher
- [ ] `perf.rs` semantic case: 200 ms on the 5k corpus, query embedding included when the real model is present; first-run throughput recorded
