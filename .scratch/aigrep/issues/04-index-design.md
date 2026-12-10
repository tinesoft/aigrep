Type: grilling
Status: open

## Question

How is the index built and kept up to date? Decide:

- **SQLite + FTS5 schema.** Tables for sessions, messages and sources. What goes into the FTS table
  (text, code, shell output, diff lines?). The tokenizer (`unicode61` vs `trigram`; trigram helps
  substring and literal mode but grows the index). Where hit ranges come from for highlighting.
- **Incremental rescans.** Rescan a file when its (mtime, size) changes. How whole-file stores
  (a SQLite `state.vscdb`, an append-only `.aider.chat.history.md`) split into sessions without a
  full re-parse each time. How deletions are handled.
- **Streaming.** The TUI must be usable while indexing runs. Decide the writer thread vs reader
  connections (WAL mode), how batches are committed, and how the splash and status bar get
  progress.
- **Read-only stores.** `?mode=ro&immutable=1` vs copying to a temp file for SQLite stores that a
  running editor holds open (WAL files). Pick one rule for all adapters.
- **Schema versioning.** On a schema change, rebuild or migrate? What `aig index --rebuild` does.
- **Location and size.** The platform data dir (decided). Is there a size budget for ~5k sessions?

Redaction comes in here as well: are secrets redacted *before* indexing (so they're never stored)
or at display time? `R` (reveal) suggests the raw text must be reachable somewhere. Decide where.

Input from [Secret redaction ruleset](06-redaction-ruleset.md): the research recommends redacting
*before* indexing, so the index never holds secrets, with reveal and unredacted export re-reading the
original store file.

Input from [Harness store: opencode](19-harness-store-opencode.md), Antigravity, Kilo Code and goose:
several SQLite stores stay open in WAL mode while their harness runs, and `?mode=ro&immutable=1`
(from `plan.md`) can miss recent data or read corrupt pages. The options are `mode=ro` (which may
create `-shm` files next to the store) or copying the db + `-wal`/`-shm` to a temp dir.
