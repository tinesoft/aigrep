# 11: Upload the Semantic model assets

**What to build:** the assets ticket 04 packs are uploaded to aigrep's GitHub releases under the `semantic-models-v1` tag, so the URLs and checksums in the manifest serve real files and `aigrep index --semantic` can download them.

See the [semantic search spec](../spec.md), "Model and runtime", and [ADR 0004](../../../docs/adr/0004-semantic-search-downloads-its-model-on-explicit-request.md).

**Blocked by:** 04

**Status:** ready-for-human (the upload needs the maintainer's GitHub release rights)

- [ ] The `semantic-models-v1` release exists and is not marked as the latest aigrep release
- [ ] Both assets uploaded, each with its LICENSE and NOTICE
- [ ] Each asset fetched back through its manifest URL (following GitHub's redirect) matches the manifest's size and sha256
