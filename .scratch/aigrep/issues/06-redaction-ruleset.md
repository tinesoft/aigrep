Type: research
Status: resolved

## Question

What secret-detection ruleset should aigrep use to redact secrets in every list, the reader,
exports and `--json`? Survey the primary sources: gitleaks' default config, trufflehog detectors,
GitHub secret-scanning token formats, and the documented key prefixes of the main AI and cloud
vendors (`sk-`, `sk-ant-`, `ghp_`/`gho_`/`github_pat_`, `xai-`, AWS `AKIA…`, Google `AIza…`, Slack,
Stripe, JWTs, PEM private keys).

Recommend a **small** ruleset (~20–40 regexes plus an entropy check for `*_KEY=`/`*_TOKEN=`/
`*_SECRET=` assignments) that is cheap enough to run on every indexed message, ideally as one
`regex::RegexSet` pass. Estimate the false-positive risk for each rule. List Rust crates worth
using or copying from (licence matters). Cite sources.

## Answer

The full findings are in [`research/redaction-ruleset.md`](../research/redaction-ruleset.md).

- **Ruleset.** 32 rules (about 30 after merges): AI vendors 9, code hosts and registries 6, cloud 5,
  SaaS 6, structural/generic 6. A specific rule beats the generic one. Output keeps the vendor
  prefix (`sk-…████████`).
- **Entropy rule.** For values assigned to `*_KEY=`/`*_TOKEN=`/`*_SECRET=`: 10–200 chars, not only
  letters and separators; skip placeholders, variable references and names like `max_tokens` /
  `public_key` / `key_id`; Shannon entropy ≥ 3.5 bits per char (≥ 3.0 for UPPER_SNAKE dotenv
  lines).
- **Performance.** `RegexSet` gives no positions, so use a case-insensitive `aho-corasick` keyword
  pass → only the candidate regexes → the entropy check. Not benchmarked yet.
- **Where.** Redact before writing to SQLite/FTS5, so the index never holds secrets. Reveal and
  unredacted export re-read the original store file. (This feeds
  [Index design](04-index-design.md).)
- **Licences.** `regex` and `aho-corasick` are MIT/Apache. Regexes are copied from gitleaks and
  ripsecrets (MIT, keep the notice). trufflehog is AGPL, used for reference only.
- **False-positive risks.** The generic rule on hashes, UUIDs and base64; sample JWTs in docs;
  Twilio `SK`+hex vs digests; the `sk-` catch-all; AWS `…EXAMPLE` keys (allowlisted).
- **To verify.** `sk-ant-oat01-` and `ya29.` came from memory; ripsecrets' scorer may have an
  off-by-one bound.
