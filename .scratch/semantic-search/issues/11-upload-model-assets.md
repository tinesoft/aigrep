# 11: Upload the Semantic model assets

**What to build:** the assets ticket 04 packs are uploaded to aigrep's GitHub releases under the `semantic-models-v1` tag, so the URLs and checksums in the manifest serve real files and `aigrep index --semantic` can download them.

See the [semantic search spec](../spec.md), "Model and runtime", and [ADR 0004](../../../docs/adr/0004-semantic-search-downloads-its-model-on-explicit-request.md).

**Blocked by:** 04

**Status:** resolved

- [x] The `semantic-models-v1` release exists and is not marked as the latest aigrep release
- [x] Both assets uploaded, each with its LICENSE and NOTICE
- [x] Each asset fetched back through its manifest URL (following GitHub's redirect) matches the manifest's size and sha256

## Comments

- Uploaded on 2026-12-20 at the maintainer's request, with `gh release create semantic-models-v1 --latest=false`: https://github.com/tinesoft/aigrep/releases/tag/semantic-models-v1
- GitHub marked it "Latest" anyway. `gh release edit v1.0.2 --latest` restored v1.0.2, and `releases/latest` now returns `v1.0.2`.
- Both tars fetched back through their manifest URLs, following the redirect, match the manifest's sha256: english `181361434b68…afdd`, multilingual `0aaec9b7eb93…1aac`.
- End to end: `aigrep index --semantic --yes` in a throwaway `AIGREP_HOME` showed the prompt text, then "downloaded english · 46 MB in 1s", installed the Semantic model and started embedding. It was stopped during embedding, after the download had been shown to work.
