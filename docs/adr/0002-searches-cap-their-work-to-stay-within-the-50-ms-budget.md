# Searches cap their work to stay within the 50 ms budget

A TUI search must finish in under 50 ms on 5,000 sessions (spec US28), because results update as
the user types. Two kinds of query can't meet that if they do all their work, so aigrep caps both:

- **Scoring.** When more than 10,000 messages match (counted after facets), bm25 is skipped and a
  session's hit count stands in for its best hit's score. Recency weighting still applies. On the
  5k-session perf corpus, `the` takes 20 ms unscored and 52–62 ms scored. A term that common has
  an IDF near zero, so bm25 would barely change the order anyway. (`BM25_ROWS` in
  `crates/aigrep-core/src/query.rs`.)
- **Hit text.** A TUI query returns the text of at most 20 hits per session. Counts still cover
  every hit, and a capped session's remaining hits load on demand when it is opened.
  (`HITS_PER_SESSION`.)
- **Scanning.** When a TUI query has to scan message text (terms under 3 characters, regex,
  fuzzy), it reads at most 8 MB, newest sessions first. A scan that stops there is **partial**:
  hit counts are lower bounds and the UI shows "hits · partial". (`SCAN_BYTES`.)

Headless queries (`aigrep "<query>"`, `--json`) are never capped: scripts get complete results and
pay for them in time.

## Considered options

- **No caps, accept slower searches on big indexes.** Rejected: typing would lag on exactly the
  users with the most history.
- **Run the full search in the background and stream results.** Deferred: it needs cancellation
  and incremental merging in the results view, a larger change than v1 can carry.

## Consequences

The caps look like bugs to anyone reading the spec's relevance formula alone: don't remove them
without re-running the perf budgets (`crates/aigrep-core/tests/perf.rs`). Raising a limit is a
two-way door; removing one needs a new ADR.
