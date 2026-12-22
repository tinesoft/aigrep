# 12: Long Messages and e5 prefixes

**What to build:** a Message longer than the Semantic model's 512 tokens is matched by meaning across all its text, not only its start, and the multilingual model gets the `query: ` / `passage: ` prefixes it needs. A Hit stays one Message.

See the [semantic search spec](../spec.md), "What gets a vector" and "Model and runtime".

**Blocked by:** 03

**Status:** resolved

- [x] A Message over 512 tokens is split into overlapping chunks, each with its own int8 vector row, all removed with their Session
- [x] A Message's similarity is its best chunk's, and the best chunk is known to the caller (ticket 06 cuts the Hit's text around it)
- [x] A Query that matches only the end of a long fixture Message finds it
- [x] e5 prefixes (`query: ` for the Query, `passage: ` for Messages) applied when the manifest asks, and not otherwise
- [x] Redaction still holds for every chunk: a fixture secret never reaches what the Semantic model is given

## Comments

Built test-first in `crates/aigrep-core/tests/semantic.rs` (tiny test model; sessions with long
Messages written at runtime by `claude_session`).

- Chunking lives on `semantic::Embedder::chunks(text) -> Vec<Range<usize>>` (byte ranges of the
  Message text). `SemanticModel` tokenizes without truncation and cuts windows of
  `min(max_tokens, max_position_embeddings) − special tokens − passage prefix tokens` tokens,
  neighbours sharing 64 tokens; the first starts at 0, the last ends at the text's end. A
  Message within the limit stays one chunk. Chunks are substrings of the indexed (already
  redacted) text, so Redaction holds for every chunk.
- `vectors` gains `start`/`end` (the chunk's byte range); SCHEMA_VERSION 5 → 6 (one rebuild).
- Prefixes: `Embedder::query_prefix()` / `passage_prefix()` come from the manifest;
  `embed_missing` embeds `passage_prefix + chunk`, `search_at` embeds `query_prefix + free text`.
  `Embedder::embed` itself embeds texts exactly as given.

**For ticket 06:** the best chunk is `Hit::best_chunk: Option<Range<usize>>`, the byte range of
`HitMessage::text` whose vector matched best (set in semantic mode, `None` in the others,
`#[serde(skip)]` so no JSON changes yet). Cut the Hit's text around
`&hit_message.text[best_chunk]`; the range is always on char boundaries.
