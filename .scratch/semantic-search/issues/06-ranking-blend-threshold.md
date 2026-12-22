# 06: Semantic ranking: blend, threshold, Facets

**What to build:** semantic mode ranks like an aigrep mode: Hits above the model's threshold or matching literally, at most 200 by similarity, ordered by reciprocal-rank fusion with bm25, with Relevance and Facets as in the other modes.

See the [semantic search spec](../spec.md), "Ranking".

**Blocked by:** 03, 04 (the conversion script, for the eval set's real model), 12

**Status:** resolved

- [x] Free text left after Facets and `-term`s embedded once per Query
- [x] Threshold from the manifest; cap of 200 similarity Hits; literal matches always count
- [x] RRF of similarity and bm25 ranks (k = 60 to start); Relevance from the best Hit with the recency weight
- [x] `-term` drops Sessions as in literal mode; a Query without free text lists by recency
- [x] Hit text cut around the best chunk; `ranges` for literal matches only; `similarity` in `--json`
- [x] An eval set of ~30 Query → Session pairs on the fixture corpus, run with the real English model (converted locally by ticket 04's script, loaded with `--semantic-model <path>`) behind an opt-in flag; threshold and k tuned on it

## Comments

Built test-first in `crates/aigrep-core/tests/semantic.rs` (tiny test model) and
`crates/aigrep/tests/cli.rs` (`--json`), plus the opt-in eval set in
`crates/aigrep-core/tests/semantic_eval.rs`.

- **Threshold**: english **0.57**, multilingual **0.81**, in `tools/scripts/semantic-models.json`
  and mirrored in `semantic::THRESHOLDS` (`semantic::builtin_threshold(id)`); a test keeps the two
  equal. The tars are unchanged (same sha256). `Manifest::threshold()` prefers the built-in value
  over the installed one, so a re-tuned threshold applies without reinstalling. A local model file
  aigrep doesn't know may carry its own `threshold` in `aigrep-model.json`; without one, every
  Message counts by meaning (up to 200).
- **Ranking**: a Hit is a Message above the threshold (the 200 most similar at most) or a literal
  match of the free text (found exactly as literal mode finds it, every role, capped like literal
  mode in the TUI). Score = Σ 1/(k + rank) over the similarity rank and the bm25 rank (tied bm25
  scores share their average rank; unscored literal matches all tie). **k = 60**
  (`semantic::RRF_K`): the eval set shows no difference anywhere from k = 1 to 60, because a
  paraphrased Query rarely matches literally and an identifier Query's literal match is also near
  the top by meaning. Relevance = best Hit's score × the usual recency weight.
- **Text**: a Hit by meaning alone is cut to its best chunk (`HitMessage::text`); a Hit with
  literal `ranges` keeps the whole text, because the reader highlights `ranges` in the whole
  Message. `Hit::best_chunk` stays a range of the whole text.
- **`similarity`**: `Hit::similarity` (best chunk's cosine, clamped to 0–1); `--json` in semantic
  mode adds `similarity` to every line (`null` for a tool Message matched only by its words: it
  has no vector). MCP is ticket 09.
- The model keeps the last Query's vector (`SemanticModel::embed_query`), so re-sorting or
  regrouping doesn't embed again.

**Eval** (42 Queries → Sessions over every harness fixture, 32 paraphrases sharing few words with
their Session and 10 exact identifiers, plus 6 nonsense Queries; recency neutralised):

| model | threshold | recall@1 | recall@3 | MRR | hits per nonsense Query |
| --- | --- | --- | --- | --- | --- |
| english | 0.57 | 0.81 | 0.83 | 0.84 | 0.5 |
| english | none (top 200) | 0.81 | 0.83 | 0.85 | 200 |
| multilingual | 0.81 | 0.71 | 0.81 | 0.77 | 0.7 |

English: expected Sessions' best similarity spans 0.53–0.85, nonsense Queries' 0.53–0.57; 0.58
loses one Query. Multilingual (on an English corpus): expected 0.79–0.92, nonsense 0.75–0.82.
The fixture corpus is small (~200 user/agent Messages), so a large real index may let more
nonsense through at these thresholds; re-tune when a bigger eval exists.

Run it (needs a converted model, see ticket 04; debug build, ~30 s english, ~80 s multilingual):

```sh
AIGREP_SEMANTIC_EVAL=<aigrep-semantic-english-v1.tar> cargo test -p aigrep-core --test semantic_eval -- --nocapture
# add AIGREP_SEMANTIC_EVAL_SWEEP=1 (or =0.55,0.57,0.59) for the similarity spread and a threshold × k sweep
```

It asserts recall@3 ≥ 0.8, MRR ≥ 0.7 and ≤ 2 hits per nonsense Query; without
`AIGREP_SEMANTIC_EVAL` it passes without doing anything.
