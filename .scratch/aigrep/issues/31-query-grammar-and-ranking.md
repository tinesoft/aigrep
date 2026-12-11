# Query grammar and ranking

Type: grilling
Status: resolved

## Question

How exactly does aig read a query and order its results? The base is settled
([Index design](04-index-design.md): FTS5 `trigram` candidates, a trigram prefilter for regex, a scan
below 3 characters, hit ranges computed in Rust), and `plan.md`'s *Query language* lists the syntax. Still
open:

- **Grammar:** how free-text terms combine (one phrase, or AND of terms), what quoting and `-term` mean
  in each match mode, which tokens are invalid and what an invalid token does to the search.
- **Ranking:** what "relevance" means for a message, a session and a group, and how the recency boost
  weighs against `bm25()`; how relevance works in regex and fuzzy mode, where `bm25()` has nothing to
  rank on.

Graduated from the map's *Not yet specified* → "Query parser and ranking".

## Answer

Grilled 2026-12-11. Written into `plan.md`'s *Query language*.

**Grammar**

- **Facets are parsed in every match mode.** A token `-?key:v1,v2` whose key is a facet key is a facet.
- **Literal mode:** free-text terms are **ANDed within one message**: a message is a hit when it
  contains every term, in any order. `"…"` asks for an exact phrase. `-term` (and `-"phrase"`)
  **excludes every session** that contains it in any message, not just the matching messages. This
  changes the prototype, which joins all free text into one substring.
- **Regex mode:** the remaining free text is **one pattern**, spaces included, with no quoting and no
  `-term`. A `word:` token whose key isn't a facet key is regex text, so `https?://` and `\w+:` work.
- **Fuzzy mode:** the remaining free text is one nucleo pattern; whitespace-separated atoms must all
  match. No quoting, no `-term`.
- **Case:** case-insensitive in every mode (matches the index's `case_sensitive 0`). In regex mode,
  `(?-i)` opts back in. No smart-case.
- **Invalid tokens:**
  - In the TUI, an unknown facet key (literal and fuzzy modes) or an invalid facet value is shown in
    `bad` and **ignored**, and the search runs on the rest. Only an invalid regex stops the search,
    as `plan.md` already says.
  - The headless CLI is strict: any invalid token prints an error to stderr and exits 2.

**Ranking**

- **Literal mode:** a message's score is `bm25()`. A session's **relevance** is its best hit's score
  × a recency factor `0.5 + 0.5·2^(−age_days/30)` (30-day half-life, never below half), so recency
  breaks near-ties but never buries a strong match.
- **Regex mode and queries under 3 characters** (scanned): relevance is the session's hit count × the
  recency factor.
- **Fuzzy mode:** relevance is the session's best nucleo score × the recency factor.
- **Groups:** ordered by hit count, as in the prototype. Sessions inside a group are ordered by the
  current sort (relevance, newest or oldest).
- **The `relevance` bar** shows each session's relevance divided by the best one in the current
  results.

**Settled without a ticket** (the map's other "may still hold a decision" items): the TUI model
layer, the headless CLI surface and the testing strategy. `/to-spec` takes their defaults from
`plan.md`, the prototype and aikill.
