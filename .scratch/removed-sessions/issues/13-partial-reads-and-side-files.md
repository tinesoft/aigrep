# 13: Tell a partial read apart from a notice, and see side files in the guard

**What to build:** what the check of ticket 11 found at 0c57ec2 (1 and 2 reproduced).

See the [spec](../spec.md), "What counts as removed" and "Rebuilds".

**Blocked by:** 11

**Status:** resolved

- [x] 1. A warning that lost nothing doesn't make a read partial. Goose and Devin warn when the database schema is newer than aigrep knows, even if every session read fine: today no deleted session of that store is then marked removed, dropped under `delete` or cleaned up, the guard says the store can't be read, and the store is read again at every rescan (2.3 s against 12 ms on 3,005 sessions)
- [x] 2. When an adapter knows which sessions it couldn't read (Zed's unknown-version and corrupt threads), only those stay as they are: other sessions deleted from the same file are removed as usual
- [x] 3. The guard sees the side files of a session made of several files (opencode's legacy tree, Copilot CLI, Grok Build, Kiro): unreadable or deleted beside an unchanged main file, the session is asked about when a rebuild would lose its messages. The spec's "a session can't have left any other" is corrected
- [x] 4. Counting for the switch to `delete` doesn't read stores on the UI thread (`choose_removed` in `app/cleanup.rs`)
- [x] Still true: findings 1–7 of ticket 11, and a format change with nothing at stake stays silent
- [x] Tests

## Comments

All fixed, each from a test that failed first (`aigrep-core/tests/partial_reads.rs`, `side_files.rs`;
`aigrep/tests/removed_cleanup.rs`).

- **1, 2.** Each adapter says with a warning which sessions it cost (`Lost`): none, some it can name, or it
  can't tell. The core keeps only those. It can't tell when a file or query fails, or when a newer schema
  gave no session at all. A no-op rescan of 3,000 Goose sessions with a newer schema: 2.3 s before, 15 ms now.
- **3.** Adapters list the files beside a store file (`Adapter::beside`), and the Index records how many were
  there: `store_files.beside`, with `lost` from 1 and 2, so the schema is now 8. The guard lists and opens
  them, and reads the session only when one is missing or closed. Vibe, Cline and Kilo Code had the same gap
  and are covered too. Guard with nothing changed: 5,000 Claude Code sessions 17–19 ms before, 22–25 ms now;
  opencode's legacy tree, 2,000 sessions in 80,000 files, 6–8 ms before, about 150 ms now.
- **Indexes of schema 7 and older** don't record that number. There a session is read when a file it expects
  is missing, or when a folder that holds only such files changed after its main file did (same tree: 54 ms
  before, 215–320 ms now).
- **Kiro:** a subagent session whose parent's messages are gone was taken for one the settings leave out. It
  is now a removed session.
- **4.** A thread counts through its own read connection. The answer waits for another modal to close.

Such a session counts as one whose store can't be read, so the existing copy says that even when a file
beside it was deleted. New copy, not in the design yet: the toast "still counting the removed sessions".

Known limits:

- The number of files beside a store file is the one at its last read. Files added since without a change to
  the main file aren't in it, so losing as many again goes unnoticed.
- When the main file changes, or on `reindex`, a session whose side files were deleted is read as it is now,
  with fewer messages, as any session its harness shortened.

- The check of this ticket at 3ce81d5 confirmed every fix and found one more gap, now closed: a count that finished behind another modal could switch to `delete` without asking about a session that vanished meanwhile. It counts again once the modal closes.
