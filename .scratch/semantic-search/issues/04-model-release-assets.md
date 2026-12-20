# 04: Convert and pack the Semantic models

**What to build:** a script turns the two pinned models into the assets aigrep will download: f16 safetensors packed with their tokenizer, LICENSE and NOTICE, with sizes and sha256 recorded in the manifest. A maintainer can then upload them (ticket 11), and anyone can run the real English model locally with `--semantic-model <path>` before the upload.

See the [semantic search spec](../spec.md), "Model and runtime", and [ADR 0004](../../../docs/adr/0004-semantic-search-downloads-its-model-on-explicit-request.md).

**Blocked by:** none

**Status:** resolved

- [x] A script in `tools/scripts/` converts snowflake-arctic-embed-xs and multilingual-e5-small to f16 safetensors, packs each with its tokenizer, LICENSE and NOTICE, and prints sizes and sha256
- [x] Both licences checked again at the pinned revision; Hugging Face revisions recorded in the manifest
- [x] The manifest records each asset's file names, size and sha256, and the `semantic-models-v1` URLs it will be served from
- [x] `THIRD_PARTY_NOTICES.md` names both models

## Comments

`tools/scripts/semantic-models.mjs` builds one reproducible tar per model:
`aigrep-semantic-english-v1.tar` (45.9 MB) and `aigrep-semantic-multilingual-v1.tar` (252.4 MB).
Each holds the f16 `model.safetensors`, `config.json`, `tokenizer.json`, `aigrep-model.json`
(pooling, prefixes, dims), `LICENSE` and `NOTICE`. `tools/scripts/semantic-models.json` is the
manifest. It pins the Hugging Face revisions and source sha256, and records each tar's
`semantic-models-v1` URL, size and sha256 and every file inside it. The script checks each
licence against the README at the pinned revision: Apache-2 for arctic-embed-xs (stated in its
README's License section; its front matter has no `license:` field) and `license: mit` for
e5-small. Neither repo has a LICENSE file, so the texts come from apache.org and microsoft/unilm.
`threshold` stays `null` until ticket 06 tunes it. It's deliberately left out of the tar so that
tuning it doesn't change the uploaded file. Nothing has been uploaded: that's ticket 11.
