# 02: Redact secrets before indexing

**What to build:** Secrets in transcripts never reach the index or any output. Every message is redacted before it is written, with the ruleset from the redaction research (about 30 rules plus an entropy check on `*_KEY|TOKEN|SECRET=` values), so search output shows `sk-…████████` instead of the key.

See the [aigrep v1 spec](../../aigrep/spec.md).

**Blocked by:** 01

**Status:** ready-for-agent

- [ ] An `aho-corasick` keyword prefilter, then the candidate regexes, then the entropy check; output keeps the vendor prefix
- [ ] Regexes copied from gitleaks and ripsecrets with their MIT notice; nothing from trufflehog
- [ ] Each rule has a positive and a negative test, including the known false-positive risks (hashes, UUIDs, sample JWTs, AWS `…EXAMPLE` keys)
- [ ] A secret planted in a fixture is absent from the index file and from headless output
- [ ] Changing the ruleset bumps the index format version
- [ ] Unverified prefixes (`sk-ant-oat01-`, `ya29.`) are checked against vendor docs before they ship
