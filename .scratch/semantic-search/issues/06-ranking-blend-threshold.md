# 06: Semantic ranking: blend, threshold, Facets

**What to build:** semantic mode ranks like an aigrep mode: Hits above the model's threshold or matching literally, at most 200 by similarity, ordered by reciprocal-rank fusion with bm25, with Relevance and Facets as in the other modes.

See the [semantic search spec](../spec.md), "Ranking".

**Blocked by:** 03, 04 (the conversion script, for the eval set's real model), 12

**Status:** ready-for-agent

- [ ] Free text left after Facets and `-term`s embedded once per Query
- [ ] Threshold from the manifest; cap of 200 similarity Hits; literal matches always count
- [ ] RRF of similarity and bm25 ranks (k = 60 to start); Relevance from the best Hit with the recency weight
- [ ] `-term` drops Sessions as in literal mode; a Query without free text lists by recency
- [ ] Hit text cut around the best chunk; `ranges` for literal matches only; `similarity` in `--json`
- [ ] An eval set of ~30 Query → Session pairs on the fixture corpus, run with the real English model (converted locally by ticket 04's script, loaded with `--semantic-model <path>`) behind an opt-in flag; threshold and k tuned on it
