# 07: Semantic coverage, catch-up and the 200 ms budget

**What to build:** the first `index --semantic` shows progress and survives Ctrl-C; headless searches embed what's missing before answering; Semantic coverage is computed and exposed; the TUI-side search fits 200 ms on the perf corpus.

See the [semantic search spec](../spec.md), "Coverage and speed", and [ADR 0005](../../../docs/adr/0005-semantic-searches-run-on-enter-within-200-ms.md).

**Blocked by:** 03

**Status:** resolved

- [x] Foreground run on all cores; stderr progress (coverage %, Messages done, time remaining); batches committed so Ctrl-C keeps the work and the next run continues
- [x] Headless `--mode semantic` embeds Messages without vectors first (progress on stderr, stdout clean)
- [x] Core exposes Semantic coverage, model id and bytes; `sources --json` gains `semantic: { model, coverage, bytes } | null`
- [x] `perf.rs` semantic case: 200 ms on the 5k corpus, query embedding included when the real model is present; first-run throughput recorded

## Comments

**Built (ticket 07)**, test-first. Core seam: `crates/aigrep-core/tests/semantic.rs`. CLI seam:
`crates/aigrep/tests/cli.rs` and `crates/aigrep/tests/progress.rs`. Perf: `crates/aigrep-core/tests/perf.rs`.

- **Coverage:** `Aigrep::semantic_status() -> Option<semantic::SemanticStatus { model, embedded,
  total, bytes }>`, plus `.coverage()` (0–1, and 1 when there's nothing to embed). It reads only
  the manifest and two counts, so it never loads the model. `bytes` = the model's files plus its
  vector blobs.
- **Progress:** `index --semantic` and headless `--mode semantic` write
  `embedding · 42% semantic coverage · 320/1000 messages · 1m 05s left` to stderr. On a terminal
  the line redraws in place; otherwise it prints at most one line a second, plus the last line. It's
  silent when nothing is missing, and stdout carries only the results.
- **Ctrl-C:** each batch of 32 was already committed on its own, and a test pins that: an
  interrupted run keeps its batches and the next run continues. I also checked it by hand with the
  real model: SIGINT at 3,328/93,644, and the next run started at 3% with 90,316 to go.
- **All cores:** candle (gemm) and tokenizers run on rayon's global pool, which already uses every
  core (`RAYON_NUM_THREADS` overrides it). Nothing needed setting.
- **`sources --json`:** every harness line gains `semantic: { model, coverage, bytes } | null`.
  It's index-wide and repeated on each line, so "one JSON line per harness" still holds. MCP
  `list_sources` is unchanged.

**Perf (5k corpus: 93,644 user and agent Messages; aarch64 Linux, 18 threads, release build, other
builds running at the same time):**

- With the real English model (`AIGREP_SEMANTIC_MODEL=<english tar>`), median per Query with
  query embedding included (the Queries take turns so the model's last-Query cache never helps):
  sentence 61.6 ms, one word 61.5 ms, rare id 58.2 ms, facets 38.9 ms, exclusion 53.9 ms. That's
  well under 200 ms. 81.8 MB of vectors plus the model.
- Without the real model (CI): the tiny model embeds the Queries, and every Message gets a hashed
  384-wide vector, so the scan reads the same bytes as with the real model. Searches take
  27–39 ms; the case adds about 15 s.
- **First-run throughput (real English model, ticket 12 chunking included): 93,644 Messages in
  1 h 14 m ≈ 21 Messages/s** (`aigrep index --semantic`, synthetic Messages averaging about
  1.7 KB). Before chunking it was about the same, roughly 21–22/s. That makes the first run on a
  large Index long. The progress line and the resumable batches cover it, but 09's background
  embedding on half the cores will be about half this rate. Making it faster (shorter max length
  for the first pass, f16 matmuls, bigger batches) is a candidate follow-up, not done here.
- The tiny-model first run (no hashing) took 169 s for the corpus, mostly tokenising 512-token
  texts. That's why CI uses hashed vectors.
