# 04: Publish the Semantic model assets

**What to build:** the two pinned models are converted, checksummed and uploaded to aigrep's GitHub releases under the `semantic-models-v1` tag, and the manifest in the code points at them.

See the [semantic search spec](../spec.md), "Model and runtime", and [ADR 0004](../../../docs/adr/0004-semantic-search-downloads-its-model-on-explicit-request.md).

**Blocked by:** none

**Status:** ready-for-human (the upload needs the maintainer's GitHub release rights)

- [ ] A script in `tools/scripts/` converts snowflake-arctic-embed-xs and multilingual-e5-small to f16 safetensors, packs each with its tokenizer, LICENSE and NOTICE, and prints sizes and sha256
- [ ] Both licences checked again at the pinned revision; Hugging Face revisions recorded in the manifest
- [ ] Assets uploaded to the `semantic-models-v1` release (maintainer)
- [ ] `THIRD_PARTY_NOTICES.md` names both models
