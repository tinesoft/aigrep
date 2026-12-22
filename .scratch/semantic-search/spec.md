# Spec: semantic search

Status: ready-for-agent

The fourth **Match mode**, shipped in v1.1: semantic search finds Hits by meaning, even when they share
no words with the Query. It's off until the user runs `aigrep index --semantic` and confirms the
download of a **Semantic model**. Vocabulary is from [`GLOSSARY.md`](../../GLOSSARY.md); the new terms
are **Semantic model** and **Semantic coverage**. The decisions that shape it are
[ADR 0004](../../docs/adr/0004-semantic-search-downloads-its-model-on-explicit-request.md) (the model
is downloaded on explicit request), [ADR 0005](../../docs/adr/0005-semantic-searches-run-on-enter-within-200-ms.md)
(TUI searches run on Enter within 200 ms) and
[ADR 0006](../../docs/adr/0006-semantic-search-runs-on-candle-over-int8-vectors-in-sqlite.md) (candle,
int8 vectors in SQLite). The plan (`docs/design/plan.md`) and the prototype
(`docs/design/Main.dc.html`) stay canonical for every screen and piece of copy once the design ticket
has been confirmed and synced.

## Problem Statement

A developer remembers *what* a past Session was about but not the words in it: "the time the JWT was
stale and re-login fixed it" was typed as "auth token expired" last week. Literal, regex and fuzzy
all match words, so the Session stays lost. An agent calling the MCP server has the same problem
worse: it never knows the words the user used.

## Solution

`aigrep index --semantic` downloads a Semantic model once, after the user confirms, and gives every
user and agent Message a vector. Semantic mode then ranks Messages by meaning blended with word
matching, everywhere a Match mode exists: the TUI (`tab`), the headless CLI (`--mode semantic`) and the
MCP server (`mode: semantic`). Nothing changes for users who never opt in, except a binary about 1.5 MB
larger (xz-compressed: candle about 0.8 MB, the download's HTTPS client about 0.65 MB, measured in
tickets 03 and 05).

## User Stories

### Opting in

1. As a user, I want semantic mode shown greyed out until I enable it, with the hint
   `aigrep index --semantic`, so that I know it exists and how to turn it on.
2. As a user, I want `aigrep index --semantic` to tell me the model's size and host and ask before it
   downloads anything, so that aigrep never uses the network without my consent.
3. As a user, I want the English model (about 46 MB) by default and `--semantic-model multilingual`
   (about 250 MB, about 100 languages, matching across languages) when I write in other languages,
   so that I only download what I need.
4. As a user on a machine without network, I want `--semantic-model <path>` to use a model file I
   fetched myself, so that I get semantic search without aigrep touching the network.
5. As a user running `npx @aigrep/cli`, I want the model to survive npx cache clears and aigrep
   upgrades, so that I download it once.
6. As a user, I want the first run to show Semantic coverage and the time remaining, and Ctrl-C to
   keep the work done so far, so that I never redo a long run.
7. As a user, I want a new model version to ask before it downloads, so that nothing large arrives
   silently.
8. As a user, I want `aigrep index --no-semantic` to delete the model and every vector, so that I can
   take back the disk space.

### Searching

9. As a user, I want `tab` to reach semantic mode in the TUI once it's enabled, so that it's one key
   away.
10. As a user, I want a semantic search to run on Enter or when I pause typing, so that typing stays
    smooth.
11. As a user, I want Facets and `-term`s to work exactly as in the other modes, so that I can narrow
    a semantic search the way I already know.
12. As a user, I want exact identifiers (`E0502`, `useEffect`) to still rank well in semantic mode, so
    that switching modes never loses an obvious Hit.
13. As a user, I want only Messages close enough in meaning to count as Hits, capped at 200, so that
    nonsense Queries don't return everything.
14. As a user, I want results ordered by Relevance as in the other modes, so that semantic results
    feel like aigrep results.
15. As a scripter, I want `aigrep --mode semantic "<query>" --json` with a similarity score per Hit,
    and complete results, so that scripts can rely on it.
16. As an agent, I want `search_sessions` to offer `mode: semantic` when it's enabled, and to tell me
    to ask the user to run `aigrep index --semantic` when it isn't, so that I can find past work by
    meaning.
17. As a user, I want to choose semantic as the mode a new Query starts in, in Settings, so that I
    don't press `tab` every time.

### Staying current

18. As a user, I want new Messages to become searchable by meaning in the background while the TUI
    runs, without making it sluggish, so that semantic search keeps up.
19. As a user, I want to see Semantic coverage, the model and its disk size on the Start screen, in
    Settings and in `aigrep sources --json`, so that I know what semantic search covers.
20. As a user, I want a TUI search to say "partial" while coverage is below 100%, so that I know some
    Messages aren't matched yet.

## Implementation Decisions

### Model and runtime (ADR 0004, ADR 0006)

- Two Semantic models, pinned by each aigrep version in a manifest (id, file names, sha256, size,
  similarity threshold, dimension):
  - `english` (default): snowflake-arctic-embed-xs, Apache-2.0, 384 dims, 512 tokens. Shipped as f16
    safetensors (our conversion), about 46 MB with its tokenizer.
  - `multilingual`: multilingual-e5-small, MIT, 384 dims, 512 tokens, about 100 languages. Shipped as
    f16 safetensors (our conversion), about 250 MB with its tokenizer. e5 needs its `query: ` /
    `passage: ` prefixes.
- Hosted on aigrep's own GitHub releases, under a dedicated tag per model generation
  (`semantic-models-v1`) so a model isn't re-uploaded with every aigrep release. Each asset carries
  its LICENSE/NOTICE; `THIRD_PARTY_NOTICES.md` names both models.
- Runtime: candle 0.11 (BERT and XLM-R) with `tokenizers` 0.23 (`default-features = false,
  features = ["fancy-regex"]`). Both synchronous, so `aigrep-core` stays free of tokio. Check
  `tokenizers` 1.0 (released 2026-12-15, untested) before pinning.
- Download: a synchronous HTTPS client with rustls (`ureq`), used only by `index --semantic`. It
  follows GitHub's redirect to the asset host, writes to a temp file, verifies sha256, then moves
  it into place. No other code path may open a socket; a test asserts it.
- The model lives in `<data dir>/semantic/<model id>/`, even with `[index] location = "cache"`.
- The MCP server never downloads.

### What gets a vector

- Only user and agent Messages, after Redaction (the model never sees a secret).
- A Message longer than the model's 512 tokens is split into overlapping chunks; each chunk gets a
  vector. A Message's similarity is its best chunk's. A Hit stays one Message.
- Vectors are int8 (per-vector scale), one row per chunk, in aigrep's SQLite file, tagged with the
  model id. A Query scans them all. Switching model deletes every vector and recomputes.
- Vectors follow the Index's mirroring: a Session leaving the Index takes its vectors with it.

### Ranking

- The free text left after Facets and `-term`s is embedded once per Query.
- A Message is a Hit when its similarity is above the model's threshold (from the manifest), or when
  it matches the free text as a literal Query would; at most 200 Hits by similarity per Query. A
  local model file that names no threshold (in its `aigrep-model.json`) gets the default model's.
- Hits are ordered by reciprocal-rank fusion of the similarity rank and the bm25 rank (k = 60 to start;
  tune on the eval set). Relevance stays "taken from the best Hit, weighted toward recent Sessions".
- Facets and `-term`s behave as in literal mode (a `-term` drops the Sessions containing it). A Query
  with no free text lists Sessions by recency, as in every mode.
- A Hit's text is cut around its best chunk only when it has no literal term matches: `ranges` cover
  those matches in the whole text (where the reader highlights them), and are empty otherwise.
  `--json` and MCP add `similarity` (0–1) per Hit.

### Coverage and speed (ADR 0005)

- `aigrep index --semantic` runs in the foreground on all cores, with a progress line (coverage %,
  Messages done, time remaining) on stderr. Work is committed in batches, so Ctrl-C keeps it and the
  next run continues.
- The TUI watcher embeds new Messages in the background on half the cores at low priority.
- In the TUI, semantic searches run on Enter or 300 ms after the last keystroke, with a 200 ms target
  on the 5k perf corpus (perf test). The other modes keep ADR 0002's 50 ms budget and caps.
- Headless and MCP semantic searches first embed any Messages that have no vector, then answer
  (complete results, never capped, as in ADR 0002).
- With coverage below 100%, a TUI search uses what exists and shows "partial", like a capped scan.

### Surfaces

- CLI: `index --semantic [--semantic-model english|multilingual|<path>] [--yes]`, `index
  --no-semantic`; `--rebuild` keeps semantic on and recomputes vectors without downloading. `--mode
  semantic` when the model is absent exits 2 with the enable hint. `--yes` skips the prompt for
  scripts; without a TTY and without `--yes`, it refuses rather than downloads.
  When this aigrep pins a newer version of the installed model, `index` and `--mode semantic` say so
  on stderr, naming `aigrep index --semantic`, which asks before it downloads (US7).
- TUI: `tab` cycles `literal → regex → fuzzy → semantic` once enabled. Hit count reads `≤200 hits`
  in semantic mode. Status bar, Start screen Index block and Settings show model, coverage and disk
  size; the exact copy comes from the design ticket.
- Settings: the existing `[search] mode` gains `semantic`. When semantic is off, a config saying
  `semantic` starts in literal (the file isn't rewritten).
- `sources --json` gains a `semantic` object: `{ model, coverage, bytes }` or `null`.
- MCP: `search_sessions` `mode` gains `semantic`; the default stays `literal`. The tool description
  mentions semantic only when the model is present, and the recall prompt tries semantic before
  fuzzy then. Without the model, `mode: semantic` is an `isError` telling the agent to ask the user to
  run `aigrep index --semantic`.
- The network promise (spec US69, README, plan) becomes: aigrep never uses the network, except when
  you run `aigrep index --semantic` and confirm the model download.

## Testing Decisions

- Test at the seams the code already has (`search_at` with an injected clock, the fixture corpus,
  `Env`); no mocks of candle. Unit tests use a tiny test model (a few-KB random-weight BERT with the
  real tokenizer format) checked into fixtures, so tests never download.
- An eval set of about 30 Query → expected Session pairs over the fixture corpus, written by hand,
  run against the real English model behind an opt-in flag (it needs the download). It tunes the
  threshold and fusion constant, and guards against regressions.
- Download: a local HTTP test server serves a model, a corrupt one (checksum fails, nothing kept) and
  a redirect. No test reaches the internet. The tests point aigrep at it with
  `AIGREP_SEMANTIC_MODELS=<file>`, which replaces the pinned models; only debug builds read it, so
  a release binary downloads nothing but what it pins.
- No-network guard: a test runs every command except `index --semantic`, and the TUI (through its
  test harness), with networking denied. On CI it fails rather than skips when the sandbox can't
  be made.
- Perf: `crates/aigrep-core/tests/perf.rs` gains a semantic case (200 ms on the 5k corpus, including
  query embedding with the real model when present).
- Redaction: a fixture secret never reaches what the Semantic model is given (assert at the seam).

## Out of Scope

- A local model server backend (Ollama): a candidate for later (ADR 0004).
- Choosing individual languages: a multilingual model can't be cut down.
- Embedding tool, shell, diff and code Messages.
- ANN indexes (sqlite-vec, HNSW): revisit only when a full scan can't meet 200 ms (ADR 0006).
- RAG or any answer generated from Sessions.
- GPU acceleration.
