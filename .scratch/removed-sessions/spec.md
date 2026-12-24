# Spec: removed sessions

Status: ready-for-agent

aigrep keeps a **Removed session** (a session its harness no longer keeps) in the **Index** by
default, instead of deleting it with its store file. Vocabulary is from [`GLOSSARY.md`](../../GLOSSARY.md);
the new term is **Removed session**, and the new facet is `removed:`. The decision that shapes it is
[ADR 0007](../../docs/adr/0007-removed-sessions-are-kept-and-a-rebuild-asks-before-dropping-them.md).
The prototype (`docs/design/Main.dc.html`) stays canonical for every screen and piece of copy once the
design ticket has been confirmed and synced.

## Problem Statement

Harnesses delete their own sessions: Claude Code, for example, deletes transcripts after 30 days by
default. The Index mirrors the stores, so each rescan deletes those sessions from aigrep too, and the
old sessions a user comes to aigrep for are exactly the ones that are gone.

## Solution

A new setting, `[index] removed = "keep" | "delete"` (default `keep`), decides what a rescan does with
removed sessions. Kept ones stay searchable and readable, are marked, and can't be resumed or revealed.
A cleanup action drops them on request. A rebuild, which can't bring them back, never drops them
without the user's confirmation.

## User Stories

### Keeping

1. As a user, I want sessions my harness deleted to stay searchable and readable, so that aigrep
   outlives the harness's own clean-up.
2. As a user, I want removed sessions marked in results and in the reader, so that I know their
   store no longer has them.
3. As a user, I want resume and reveal off on a removed session, with a one-line reason, so that I
   don't try what can't work.
4. As a user, I want `removed:yes` and `removed:no` in my query, so that I can find or exclude them.
   Without the facet, removed sessions show.
5. As a user, I want a removed session whose store file comes back to become a normal session again.

### Deleting

6. As a user, I want `[index] removed = "delete"` to bring back the old behaviour, so that the Index
   mirrors the stores if I prefer that.
7. As a user, I want switching to `delete` in Settings to tell me how many removed sessions it drops
   and ask first.
8. As a user, I want a cleanup action in the Sources screen, in the command palette and as
   `aigrep index --prune`, always confirmed, so that I can drop removed sessions once without
   changing the setting.

### Rebuilds

9. As a user, I want aigrep to stop at launch before a rebuild that would drop removed sessions, and
   offer to export them first, so that a release never deletes my archive silently.
10. As a user, I want `aigrep index --rebuild` to ask the same, and `--yes` to skip the question.
11. As a user scripting aigrep, I want non-interactive commands to refuse such a rebuild and exit
    non-zero, leaving the Index untouched, so that cron never deletes my archive.
12. As an agent using `aigrep-mcp`, I want a clear error telling the user to run `aigrep` when the
    Index needs a rebuild that would drop removed sessions.
13. As an agent, I want each session to say whether it's removed, and no resume command for a removed
    one, so that I don't offer what can't work.

## Implementation Decisions

### What counts as removed

- Removed: the store file is gone, or the file no longer emits the session. A session is removed only
  once every copy of it (across a harness's stores) is gone.
- Not removed: a session whose content changed (shortened, compacted) is rewritten as today, without
  keeping old messages.
- Not removed: sessions a setting of the user's excludes from indexing. They leave the Index whatever
  `removed` says. Today that is `project_roots`: when a store file is no longer found but still
  exists, its sessions leave the Index, except those that were already removed (nothing could bring
  them back).
- `[index] subagents = false` excludes nothing from indexing: it hides subagent sessions at query
  time. It never marks a session removed, and a subagent session stays hidden, removed or not. The
  cleanup and the removed count cover every removed session, hidden ones included.
- Not removed: sessions of a store file aigrep can't read (no permission, a failed snapshot copy, a
  format the adapter no longer understands). They stay as they are, under `delete` too, and every
  rescan tries the file again. The same goes for the sessions a read may have left out. The adapter
  says which with each warning: none (a schema newer than aigrep knows, whose sessions all read), some
  (Zed's threads of an unknown version, or corrupt), or that it can't tell, and then every session the
  file didn't give stays. A session deleted from the file is only marked removed when it isn't one of
  those.
- Not removed: sessions in a folder aigrep can't list, or whose place a setting gives that can't be read
  (`config.toml`, Vibe's `save_dir`). "Couldn't look" is never "nothing there".
- A store file that can't be read is tried again at every rescan, whatever the Index holds of it.
- A store folder that is missing (an unmounted drive) looks like a deleted one: under `keep` its
  sessions are removed until it is back; under `delete` they go, and are indexed again once it is back.
- A removed session that a store emits again is written as usual and stops being removed.
- A removed session has one row: the best of its copies. Its other copies are deleted.
- Store files keep their rows while any of their sessions is kept, so the rescan can tell a file
  that comes back.

### Setting

- `[index] removed = "keep" | "delete"`, default `keep`, independent of `[index] watch`.
- It applies to every removed session, not only new ones. In Settings, switching to `delete` opens
  the cleanup confirmation with the count, which includes the sessions no store holds any more that no
  rescan has marked yet. Confirming rescans, then cleans up, and the toast gives the number dropped.
  If they can't be counted, nothing changes. Counting can read stores, so it runs in the background and
  the modal opens when it is done; pressing the key again meanwhile only says it is still counting, and
  leaving Settings calls the switch off. Typed into `config.toml`, it applies at the next rescan
  without asking; a running TUI shows a toast with the count afterwards.
- `config.toml` decides, because the core reads it at each rescan: a running TUI takes the value back
  from the file, and saving another setting never overwrites a hand-edited `removed`. If the switch to
  `delete` can't be saved, nothing is dropped.

### Cleanup

- One core operation drops every removed session (messages, vectors and store-file rows with them) and
  returns the count. Surfaces: Sources screen action, command palette entry, `aigrep index --prune`.
  Always available (with `delete`, the count is 0). Always confirmed; `--prune --yes` skips the
  question, and without a terminal `--prune` refuses unless `--yes`. `--prune` rescans first, so
  sessions removed since the last rescan go too, and asks nothing when there are none.
- The TUI doesn't rescan first: its watcher keeps the count current. A cleanup confirmed during a rescan
  runs right after it, and the toast gives the number really dropped. While `removed` is already
  `delete`, the confirmation says so (`removed stays "delete" · …`) instead of the `keep` line.
- A per-harness reindex in Sources is a rescan: it keeps removed sessions under `keep`.

### Rebuilds (ADR 0007)

- The Index is still never migrated. Opening an Index of another format no longer deletes it at once:
  the core reports the format mismatch and the count of removed sessions in the old Index.
- No removed sessions: rebuild silently, as today.
- Some: the caller decides. The interactive TUI shows a launch modal (export first / rebuild / quit).
  `aigrep index --rebuild` and every other headless command ask the same on a terminal. `--yes`
  confirms, and each of them takes it (a search, `--file`, `sources`, `index`). The exception is
  `aigrep index --semantic --yes`: there `--yes` agrees to the model download only, so the command
  still asks, or refuses and says to add `--rebuild --yes`. With `--rebuild`, `--yes` agrees to both.
  `--prune` goes with neither.
  Without a terminal and without `--yes` they refuse, exit non-zero and leave the Index untouched.
  `aigrep-mcp` always refuses.
- The sessions a rebuild would drop are:
  - those marked removed;
  - those that vanished since the last rescan: their store files are gone, or no longer give them;
  - those whose store can't be read now, which a rebuild couldn't read again either;
  - those made of several files whose main file is as it was, when a file beside it can't be read or is
    gone and a rebuild would give fewer messages. No rescan notices these, so they aren't removed
    sessions: they count with those whose store can't be read, under `delete` too.

  The count, the launch modal and the export use the same set. The launch modal also names the harnesses
  whose stores can't be read now, with the count of each. A session that a store now holds in
  another file (moved, archived, migrated) isn't in it, nor one a setting excludes.
- To tell, aigrep reads only the store files that are new or changed since the last rescan, those that
  held a removed session, and those that lack a file beside them. For the last it lists and opens the
  files beside each unchanged store file (opencode's legacy messages and parts, Vibe's chunks, and the
  metadata files of Copilot CLI, Grok Build, Kiro, Vibe, Cline and Kilo Code), without reading their
  content, and compares how many are there with the number the Index recorded. An Index older than
  that number (schema 7 and older) can't be compared: there the store file is read when a file it
  expects is missing, or when a folder that holds only such files changed after it did. It writes
  nothing. So a format change with nothing at stake stays silent, and about as fast as before.
- What the user agrees to is that set of sessions, not a number. If more is at stake when the rebuild
  starts (after an export, or the download of `index --semantic`), aigrep asks again, about all of it.
  `--yes` agrees each time, and prints the new count.
- Under `removed = "delete"` vanished sessions aren't counted or exported: the next rescan would drop
  them without asking, so a rebuild may too. Those already marked removed still are, until a rescan
  drops them, and so are those in a store that can't be read, which no rescan would drop.
- An Index older than removed sessions (schema 6 and older) marks none, but its vanished sessions
  count and export the same way. One from before the first release (schema 4), without the columns
  that takes, rebuilds silently.
- An Index too damaged to tell whether it holds removed sessions never counts as one without: it is
  refused the same way, saying it can't be read, and there is nothing to export. Confirming rebuilds
  it. Any other failure to read it (another aigrep writing to it, no permission, a full disk) is a
  plain error to retry, and leaves it untouched.
- `aigrep index --rebuild` always looks at the stores before it counts, whatever is marked. It counts as
  for another format instead of rescanning, so that a refusal leaves the Index byte-identical.
- Changing `[index] location` deletes no Index: the next launch opens the one at the new place, under
  the same guard, and the one left behind keeps its removed sessions.
- Export writes one Markdown file per removed session (the existing export, redacted, with front
  matter, tool calls and shell output included) into a folder the user picks, before the rebuild runs.
  Unlike the export of one session (`x`), it keeps each tool message whole, as the Index holds it,
  not only its first line. The Index caps very long messages; the export
  says so after each one it only has the start of. A code fence a message leaves open is closed, so
  that it can't take in the messages after it.
  The launch modal shows how many files are written. It redacts again with the current
  ruleset and never overwrites a file. A failed export stops the rebuild.
- Reading the old Index: what counting and export read (the removed state, and the session,
  message and store-file columns they use) stays stable across schema versions. A schema change may add to
  it, never rename or drop it, so the export works whatever changed the format.

### Surfaces

- Results and reader: a mark on removed sessions (glyph and copy from the design); resume and reveal
  off with a one-line reason. The reader's footer keeps `x export` and `esc back` before the other keys
  when they don't all fit. Reveal covers truncated messages too: the index only has them cut.
- Query: `removed:yes|no` facet, in the facet completion and help like the others.
- Start screen / Sources: the count of removed sessions where the design puts it. A harness none of
  whose stores is found any more reads `not found`, with the count of its removed sessions. `aigrep
  sources` gives the counts too, and `--json` a `removed` number.
- Headless CLI and `aigrep-mcp`: a `removed` boolean on each session; no resume command when removed;
  the facet accepted. In `search_sessions` the facet is also a boolean `removed` input. A removed
  subagent session has no resume command, even while its parent has one.
- `aigrep-mcp` on an Index it refuses: every tool returns an `isError` result that asks the user to run
  `aigrep`, and names no command that rebuilds. The next call after they settle it works, without a
  restart.

## Testing Decisions

- Core tests on the fixture corpus with `Env`: delete a store file, drop a session from a file,
  restore a file, two copies with one gone, `subagents = false`, `keep` vs `delete`, switching from
  `keep` to `delete`, cleanup counts.
- Rebuild guard: an Index with a bumped format version and removed sessions is refused by a
  non-interactive open and left byte-identical; with `--yes` it rebuilds; with none removed it
  rebuilds silently. The same with vanished sessions, on the current schema and on schema 6. For every
  file and folder of every harness's fixture, closed or deleted, it asks about exactly the sessions that
  an Index built anew would lack or hold with fewer messages.
- TUI through its test harness: marks, disabled resume/reveal, cleanup confirmation, launch modal.
- MCP: a tool call against a guarded Index returns the error; `removed` appears in results.

## Out of Scope

- An archive of removed sessions that survives a rebuild (ADR 0007, rejected for now).
- Migrating the Index.
- Restoring a removed session into its harness's store (the stores are never written).
