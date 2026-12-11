Type: grilling
Status: resolved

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

## Answer

Decided in a grilling session on 2026-12-11. All recommendations were accepted.

- **Redaction: before indexing.** Every message is redacted before it is written, so the index
  never holds a secret. `R` (reveal) and unredacted export re-read that one session from its store
  (a SQLite store is snapshot-copied again first). If the store no longer has the session, reveal
  shows "source gone · can't reveal".
- **Read-only SQLite stores: always use a snapshot copy.** Copy `db` + `-wal` + `-shm` into a temp
  dir under aigrep's data dir, open the copy, and delete it afterwards. This is one rule for every
  adapter. `immutable=1` can read torn pages while a harness writes in WAL mode, and plain
  `mode=ro` can create a `-shm` file next to the store. A store is copied only when its rescan key
  changed.
- **Tokenizer: `trigram` (`case_sensitive 0`) only.** It gives substring matching in literal mode
  and a candidate prefilter for regex mode (literal trigrams taken from the pattern), and keeps
  `bm25()`. Queries shorter than 3 characters fall back to a scan. There is no second `unicode61`
  table.
- **Schema.**
  - Tables: `store_files` (path, mtime, size: the rescan key), `sessions`, and `messages`
    (redacted text, role, optional ts and model).
  - `messages_fts` is an FTS5 table with **external content** (`content=messages`), so the text is
    stored only once. The reader and snippets read `messages` and never re-parse the store.
  - Messages of every role are indexed. Role is a column, which the `role:` facet uses.
  - The indexed text of one message is capped at 64 KB. The reader marks the cut with
    "… truncated · R reveals full".
  - There is no hard size budget. Sources reports "on disk", and the 5k-session fixture checks the
    performance budget.
  - Exact session columns are set by
    [Adapter trait and session model](30-adapter-trait-and-session-model.md).
- **Incremental rescan by store file, with a session-hash diff.**
  - The unit of change is a store file (or a db together with its `-wal`), keyed on
    (path, mtime, size).
  - When the key changes, the adapter re-reads the whole file and emits all of its sessions. The
    index compares each session's content hash and rewrites only the sessions that changed.
  - This covers whole-file stores (Aider's history file, `state.vscdb`) without special cases.
  - There are no per-row cursors or byte offsets in v1. Appending from the last offset for large
    JSONL files is a later optimisation, done only if profiling shows a need.
- **Deletions: the index mirrors the stores.** A deleted store file, or a session that a file no
  longer emits, is removed from the index. Claude Code and Gemini CLI delete sessions older than 30
  days by default (Factory Droid has a retention policy too), and aigrep follows those deletions.
  Keeping deleted sessions (archive mode) is out of scope for v1.
- **Concurrency and streaming.**
  - The index runs in WAL mode with one writer thread, which holds the only write connection.
  - Adapter threads (one per adapter, as in aikill) send parsed sessions to the writer over a
    channel.
  - The writer commits in batches, every ~250 ms or 500 sessions, whichever comes first. After each
    commit it emits `IndexProgress { done, total, harness }`. That event drives the splash log, the
    status-bar `index ████ 97%` and the Sources `⠹ indexing` state.
  - The TUI has its own read connection and re-runs the current query on each commit event, with a
    ~100 ms debounce.
  - On startup the TUI opens the existing index immediately (to meet the 150 ms budget) and runs an
    incremental rescan in the background.
- **Watcher.**
  - While the TUI runs, a `notify` watcher on each store root rescans each changed store file
    through the same writer, debounced at ~500 ms.
  - It is never relied on for changes made between runs, because every startup rescans.
  - If a watch fails (a network drive, the inotify limit), aigrep polls the rescan keys every 30 s
    instead, and Sources shows `watching` faint, not green.
  - The headless CLI does not watch.
- **Schema versioning: rebuild, never migrate.**
  - The version is kept in `PRAGMA user_version`.
  - On a mismatch, aigrep deletes the index file and reindexes, and the splash shows "index format
    changed · rebuilding".
  - A change to the redaction ruleset also bumps the version, so old text gets re-redacted.
  - `aig index --rebuild` does the same thing on demand. `aig index` runs one incremental rescan and
    exits.
- **Hit ranges: computed in Rust, not by FTS5.**
  - FTS5 finds and ranks candidates (`bm25()`). It cannot give ranges for regex or fuzzy mode, and
    in literal mode its `highlight()` marks trigram runs, not the query as typed.
  - For each hit on screen, aigrep finds the ranges in the redacted text with the matcher for the
    current match mode: `memchr::memmem`/`aho-corasick` for literal, `regex::find_iter` for regex
    and `nucleo-matcher` for fuzzy.
  - One code path serves the results list, the reader and `--json` output.
  - Alternatives considered:
    - Tantivy: regex and fuzzy match one word at a time, it would be a second store next to SQLite,
      and it would still need the same marking code.
    - Meilisearch, Typesense, Sonic: they are servers, which breaks `npx aigrep` and local-only.
    - Scanning with ripgrep's crates and no index: it can't meet the 50 ms budget, and it doesn't
      rank.
