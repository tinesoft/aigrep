# 11: Fix what the code review found

**What to build:** no path drops a session, or marks it removed, unless its harness really no longer keeps it, or the user confirmed. Found by the review of `751e07a...b04f920`; 1–6 were reproduced with throwaway tests.

See the [spec](../spec.md), "What counts as removed", "Cleanup" and "Rebuilds".

**Blocked by:** 03–10

**Status:** resolved

Losing sessions:

- [x] 1. A store file read only in part (`UnknownSchema` or `ParseErrors` on some sessions; `read_failed` in `index.rs`) leaves the sessions it didn't emit as they are, under `delete` too. Zed reproduced; check Goose, Devin and every other multi-session store
- [x] 2. A folder that can't be listed (`read_dir` error, e.g. `chmod 311`) isn't "no files": its sessions stay as they are. Today they're treated as excluded by a setting and deleted, even under `keep`
- [x] 3. `index --rebuild` always rescans before it counts, not only when nothing is marked removed
- [x] 4. A store file that was unreadable when it came back is tried again at every rescan, also when it held only removed sessions, or none after a cleanup
- [x] 5. The guard on a format change also covers a session cut from a store file that still exists (the file changed since the last rescan, and no store emits the session), and sessions of a store file that can't be read now
- [x] 6. Switching to `delete` in Settings counts and asks for vanished sessions that no rescan has marked yet (`choose_removed` in `app/cleanup.rs`), and what is dropped is what was asked, or is reported
- [x] 7. Between the answer and the rebuild, sessions that vanished meanwhile aren't dropped uncounted
- [x] The spec and ADR 0007 sentences that allowed 3 and 5 (added in tickets 04 and 10) are taken back
- [x] The rebuild export uses the most complete options the existing export has, tool messages included

Smaller:

- [x] After a damaged Index is rebuilt, the splash doesn't say "index format changed"
- [x] The export at launch shows its progress instead of freezing the screen
- [x] On a removed session, the footer keeps the hints after resume and reveal (`esc back` included) at 132 columns: the reason goes when it doesn't fit; the toast and reader header still give it
- [x] `aigrep sources` shows the removed count, also for a harness whose stores are all gone
- [x] CLI prompt and refusal: right singular ("its harness no longer keeps it")
- [x] README: a facet-only query lists no hits on the command line, so scripts need search text too
- [x] `crates/aigrep-mcp/src/failure.rs`: "agent" isn't used for the AI tool
- [x] `+N more` in the cleanup modal has a test
- [x] `no_network::the_tui_runs_with_networking_denied` no longer flakes (cause found, not a longer sleep)
- [x] Clean-ups: a rescan-context struct for `upkeep`, `summary` and `touched` in `index.rs`; facet keys and their values defined together; one `index.db` path helper; a clearer name than `Stake` beside `AtStake`

## Comments

All fixed, each finding from a test that failed first where it could be reproduced
(`aigrep-core/tests/unreadable_stores.rs`, `rebuild.rs`; `aigrep/tests/removed_cleanup.rs`, `launch_rebuild.rs`).

- **1, 2, 4.** Adapters list folders through a `Listing`, which remembers those it couldn't look into, so
  "couldn't look" can't be mistaken for "nothing there". Any warning on a read means a partial read.
  Adapters that dropped an error silently (opencode's legacy tree, Vibe, Grok Build, Kiro, Copilot CLI,
  Cline tasks) now warn. The tests close every folder and every file of every harness's fixture in turn.
- **3, 5, 7.** The guard reads only new and changed store files. `index --rebuild` counts the same way
  *instead of* rescanning: a rescan would write to the Index, and a refusal must leave it byte-identical.
  Consent is the set of sessions, checked again when the rebuild starts. On 5,000 sessions the check took
  42 ms with nothing changed and 116 ms with 500 files changed (the build: 3.7 s).
- **6.** The modal counts what no store holds any more, marked or not; the toast counts what went.
- **Export options:** tool calls and shell output were on already, by default; now explicit and tested. The
  existing export still cuts a tool message to its first line.
- **Flaky test:** an empty Index reads as wholly covered by the Semantic model, so the test went on before
  the indexer had written anything. Before: 30 failures in 30 runs under load; after: none in 160.

Known limits:

- While a store file reads with a warning (one corrupt thread in Zed's database, say), sessions deleted
  from it aren't marked removed, and it is read at every rescan.
- A session made of several files, whose main file is unchanged while one beside it can't be read, isn't
  counted by the guard.
- At 132 columns the footer has no room for all the reader's hints even without the reasons: on a removed
  session `esc back` now takes the place of `p copy prompt`. Other sessions are as before.

New copy, not in the design yet:

| Where | Copy |
| --- | --- |
| Launch modal, title, when some sessions are in a store that can't be read | `Index format changed · rebuilding drops N sessions` |
| Same, second line | `the stores. They don't give these sessions now, so a rebuild can't bring them back.` |
| Same, a row under `rebuilt` (the modal is one row taller) | `unread     N of them, whose store can't be read now: fix that first to keep them` |
| Same, `keep a copy` | `export writes each session to its own Markdown file, secrets redacted,` |
| Same, export prompt's title and toasts | `Export N sessions to a folder` · `index rebuilt · N sessions exported to …` · `index rebuilt · dropped N sessions` |
| Export prompt while it runs, under the folder | `writing · N of M files` |
| Same, the only button | `[ctrl-c] quit, rebuilding nothing` |
| Splash, after a damaged Index | `index was damaged · rebuilding` |
| Cleanup modal, for one session | `Its harness no longer keeps it, so a reindex can't bring it back.` · `[esc] keep it` (footer too) |
| Settings toast, when they can't be counted | `couldn't count the removed sessions · nothing changed · <why>` |
| Reader and results footer, removed session | `R reveal` and `r resume` without the reason when it doesn't fit; `esc back` always there |
| `aigrep sources` | `3 sessions, 1 removed` · `not found  ·  3 removed sessions kept` · total `3 sessions, 1 removed` |
| Command-line question and refusals | `(its harness no longer keeps it)` · `(its store can't be read now)` · `(their stores can't be read now)` · `(N removed, M in a store that can't be read now)` · `[e]xport it as Markdown, …` |
| `aigrep index --prune`, for one session | `its harness no longer keeps it: once dropped, aigrep can't index it again` |
