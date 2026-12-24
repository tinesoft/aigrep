# 16: Redact the language and the path of code messages in the Index

**What to build:** the Index holds no secret in a message's language or file paths, as `GLOSSARY.md` promises ("Secrets are redacted before they reach it"). Found by the review of ticket 14. Exports redact them already (ticket 15).

**Blocked by:** 15

**Status:** needs-triage

- [ ] `messages.lang` and `messages.files` are redacted before they are written (`insert` in `crates/aigrep-core/src/index.rs`)
- [ ] Every place that shows them is checked: the reader's code header, the copy toast, Split, `aigrep-mcp`, headless output
- [ ] Reveal still shows both as the store has them
- [ ] Decide how Indexes that exist now are cleaned. A format change rebuilds them, which asks when Removed sessions are at stake and drops those the user doesn't export; cleaning the rows in place contradicts "never migrated" (ADR 0007)
- [ ] Decide whether other values stored as the store gives them (project, branch, model) need the same

Smaller, in the exports (ticket 14's review):

- [ ] Files attached to a user message, to a diff whose text doesn't name them, and a code message's second and later files are in the export before a rebuild
- [ ] A tool message's file is left out only when the text names that very path, not a longer one (`/src/a.rs` and `/src/a.rs.bak`)
- [ ] A message's heading has its date when the session spans several days
- [ ] A code message whose language holds backticks (`` ```export GH=…``` ``) is still fenced so that it renders (`fenced` in `export.rs`)
- [ ] A tab after a list marker counts as the columns it fills (`list_item` in `export.rs`)
