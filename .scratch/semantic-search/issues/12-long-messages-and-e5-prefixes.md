# 12: Long Messages and e5 prefixes

**What to build:** a Message longer than the Semantic model's 512 tokens is matched by meaning across all its text, not only its start, and the multilingual model gets the `query: ` / `passage: ` prefixes it needs. A Hit stays one Message.

See the [semantic search spec](../spec.md), "What gets a vector" and "Model and runtime".

**Blocked by:** 03

**Status:** ready-for-agent

- [ ] A Message over 512 tokens is split into overlapping chunks, each with its own int8 vector row, all removed with their Session
- [ ] A Message's similarity is its best chunk's, and the best chunk is known to the caller (ticket 06 cuts the Hit's text around it)
- [ ] A Query that matches only the end of a long fixture Message finds it
- [ ] e5 prefixes (`query: ` for the Query, `passage: ` for Messages) applied when the manifest asks, and not otherwise
- [ ] Redaction still holds for every chunk: a fixture secret never reaches what the Semantic model is given
