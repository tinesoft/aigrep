# aigrep

aigrep indexes every AI coding session stored on the machine, across all harnesses, so the user can
search them, read them, and jump back to the project or resume the session.

## Language

### Sources

**Harness**:
An AI coding tool that records sessions on disk (Claude Code, Codex CLI, Cursor, …), identified by a
fixed 3-letter code (`cla`, `cdx`, `cur`, …).
_Avoid_: Agent, tool, provider, assistant

**Family**:
The vendor grouping a harness belongs to (Anthropic, OpenAI, Google, GitHub, xAI, Mistral, Editors,
Open-source/other); it decides the harness's chip colours.
_Avoid_: Vendor, provider

**Store**:
The place on disk where a harness keeps its sessions (a folder of transcript files, or a database).
_Avoid_: Data dir, history folder

**Adapter**:
The part of aigrep that knows how to find and read one harness's store.
_Avoid_: Scanner, plugin, parser

**Support level**:
How completely and reliably aigrep can read a harness's sessions: full `●` (a documented or open, stable
format with roles, project and timestamps), partial `◐` (readable, but key fields or some stores are
missing, or the format is private and changes often) or experimental `○` (a reverse-engineered or
unofficial format). Whether a session can be resumed is separate.
_Avoid_: Tier, status

**Sunset harness**:
A harness whose product no longer gets public releases, or no longer keeps sessions on disk; aigrep doesn't
support it, even for leftover sessions.
_Avoid_: Legacy harness, deprecated harness

### Sessions

**Session**:
One conversation with a harness, made of ordered messages, usually tied to a project. One session is one
id within its harness; when a harness keeps several copies of it (old and new stores), aigrep shows one.
_Avoid_: Chat, conversation, thread, task

**Subagent session**:
A session a harness starts on its own from inside another session (its parent) to do part of the work.
It belongs to the parent's project and is resumed through the parent.
_Avoid_: Sidechain, child task

**Fork**:
A new session started as a copy of an existing one; it has its own id and is a session in its own right.

**Imported session**:
A session one harness copied from another harness's store (Cline importing Claude Code); both stay in aigrep.

**Removed session**:
A session its harness no longer keeps: its store file is gone, or no longer holds it. aigrep can keep it
searchable and readable, but can't resume or reveal it. A session that was only rewritten (shortened,
compacted) is not removed; one whose harness keeps another copy elsewhere is not removed either.
_Avoid_: Orphan, stale session, deleted session

**Message**:
One turn inside a session, with exactly one role. A harness record that mixes roles (text and a tool call)
becomes several messages.
_Avoid_: Turn, entry, event

**Role**:
What a message is: user `▸`, agent `◇`, tool `⚙`, shell `$`, diff `±` or code `‹›`. "Agent" is used
only in this sense: the harness's own replies.

**Project**:
The folder a session was run in.
_Avoid_: Workspace, repo, cwd

**Orphan**:
A project whose folder no longer exists on disk; its sessions stay searchable. A session with no project
recorded is not an orphan.
_Avoid_: Deleted project, stale project

**Resume**:
Reopening a session in its own harness, from the command the harness provides. Whether a session can
resume is decided for each session, because a harness may resume only the sessions from some of its
stores. Copying a session into a new one (a fork) is not resume.
_Avoid_: Reopen, continue

**Shell hook**:
A small `aigrep` shell function the user adds to their shell once, so that choosing a project in aigrep
moves the shell into that folder when aigrep exits; without it, aigrep can only copy the path.
_Avoid_: Shell integration, cd wrapper, alias

### Searching

**Index**:
aigrep's own local copy of all sessions, built from the stores and kept up to date; the stores are
never written. By default it keeps removed sessions; the user can choose to have them leave the index
instead, or clean them up on request. Secrets are redacted before they reach it.
_Avoid_: Cache, database

**Query**:
What the user types to search: free text plus facets.

**Facet**:
A `key:value` filter in a query (`harness:`, `role:`, `after:`, `before:`, `project:`, `branch:`,
`model:`, `removed:`).
_Avoid_: Filter, tag

**Date facet**:
`after:` or `before:`. Both keep the sessions whose span overlaps the window: `after:t` keeps
sessions last updated at or after t, `before:t` sessions started before t, so a session running
across t matches both.
_Avoid_: Date filter, date range

**Match mode**:
How free text matches: literal, regex, fuzzy, or semantic, which matches messages by meaning even
when they share no words with the query (off until a Semantic model is installed).
_Avoid_: Search type

**Semantic model**:
The file that lets aigrep match by meaning: English-only by default, or multilingual. aigrep fetches it
only when the user asks and confirms; without it, semantic mode is off. Not the AI model a session ran
on, which the `model:` facet filters.
_Avoid_: Model (alone), embedder, embedding model

**Semantic coverage**:
The share of user and agent messages in the index that semantic mode can already match; below 100%
while aigrep catches up on new or past messages.
_Avoid_: Progress, embedding status

**Hit**:
One message that matches the query.
_Avoid_: Result, match

**Relevance**:
How well a session answers the query, taken from its best hit and weighted toward recent sessions; the
default order of sessions in the results.
_Avoid_: Score, rank

**Redaction**:
Replacing detected secrets with `xxx…████████` everywhere aigrep shows or writes text.
_Avoid_: Masking, scrubbing
