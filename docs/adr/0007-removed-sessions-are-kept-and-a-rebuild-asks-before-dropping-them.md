# Removed sessions are kept, and a rebuild asks before dropping them

Harnesses delete their own sessions (Claude Code, for example, deletes transcripts after 30 days by
default), so an Index that mirrors the stores loses exactly the old sessions users come to aigrep to
find. By default aigrep now keeps a Removed session: searchable and readable, marked, but not
resumable or revealable. `[index] removed = "delete"` restores the old mirroring, and a cleanup
action (Sources screen, command palette, `aigrep index --prune`) drops removed sessions on request.

The Index is still never migrated: a change of format (the schema, or the redaction ruleset, which
changes with any new or edited secret pattern) still deletes it and rebuilds it from the stores, and a
rebuild can't bring back sessions the stores no longer hold. So a rebuild that would drop removed
sessions never runs silently. An interactive `aigrep` launch stops on a modal that offers to export
them first; `aigrep index --rebuild` and the other headless commands ask too; without a terminal they
refuse and leave the Index untouched, unless `--yes` is given; `aigrep-mcp` always refuses. With no
removed sessions, rebuilds stay silent as before. `aigrep index --semantic --yes` agrees to the model
download only: dropping removed sessions there takes `--rebuild --yes`. An Index too damaged to tell is refused as well,
rather than taken for one without removed sessions.

The marks alone don't say which sessions a rebuild would lose, so the guard looks at the stores. It also counts the sessions no store holds any more that no rescan has marked: their store
files are gone, or were changed and no longer give them. That includes an Index from before removed
sessions existed, where the first upgrade would otherwise lose them silently. And it counts those whose
store can't be read now, since a rebuild couldn't read them either. To tell, aigrep reads only the store
files that are new or changed since the last rescan, so an ordinary format change stays silent and
fast. A session made of several files can lose its messages while its main file stays as it was, so the
Index records how many files were beside each store file, and the guard counts and opens them; it reads
the session only when one is missing or closed. When in doubt it asks. Under `removed = "delete"` sessions no store holds don't count, because the
next rescan would drop them without asking; those in a store that can't be read do.

The user agrees to lose a given set of sessions. If others are at stake by the time the rebuild starts,
aigrep asks again.

The same caution holds for rescans: what aigrep couldn't read or list is never taken for what a harness
no longer keeps. Only an adapter knows what a warning cost, so it says so with each one: no session, the
ones it names, or it can't tell. The core never guesses it from the kind of warning: taking them all for
a loss kept every deleted session of a store whose schema is merely newer than aigrep knows.

## Considered options

- **A separate archive of removed sessions that survives a rebuild** (their redacted, serialised
  sessions, re-inserted after it). Rejected for now: a second store of session data, with its own
  format to keep readable across releases.
- **Migrate the Index instead of rebuilding it.** Rejected: it reverses "the Index is never migrated"
  and makes every schema or ruleset change carry a migration.
- **Keep mirroring the stores.** Rejected: harness clean-ups silently empty the archive.

## Consequences

- A release that changes the redaction rules can stop aigrep at launch with a confirmation, and can
  make `aigrep-mcp` refuse tool calls until the user runs `aigrep` once.
- To count and export removed sessions from an Index of an older format, the columns that reads (the
  removed state, and the session, message and store-file columns they use) stay stable across schema
  versions, from the first released one (4) on: a schema change may add to them, never rename or
  drop them.
- Setting `removed = "delete"` in Settings asks for confirmation; the same change typed into
  `config.toml` applies at the next rescan without asking (a toast reports it when the TUI runs).
- Sessions a setting of the user's excludes from indexing (`project_roots`) are not removed
  sessions: they leave the Index whatever `removed` says. `subagents = false` only hides subagent
  sessions at query time: hidden ones can be removed sessions, and the removed count covers them.
