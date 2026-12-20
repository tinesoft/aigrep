# 04: Convert and pack the Semantic models

**What to build:** a script turns the two pinned models into the assets aigrep will download: f16 safetensors packed with their tokenizer, LICENSE and NOTICE, with sizes and sha256 recorded in the manifest. A maintainer can then upload them (ticket 11), and anyone can run the real English model locally with `--semantic-model <path>` before the upload.

See the [semantic search spec](../spec.md), "Model and runtime", and [ADR 0004](../../../docs/adr/0004-semantic-search-downloads-its-model-on-explicit-request.md).

**Blocked by:** none

**Status:** ready-for-agent

- [ ] A script in `tools/scripts/` converts snowflake-arctic-embed-xs and multilingual-e5-small to f16 safetensors, packs each with its tokenizer, LICENSE and NOTICE, and prints sizes and sha256
- [ ] Both licences checked again at the pinned revision; Hugging Face revisions recorded in the manifest
- [ ] The manifest records each asset's file names, size and sha256, and the `semantic-models-v1` URLs it will be served from
- [ ] `THIRD_PARTY_NOTICES.md` names both models
