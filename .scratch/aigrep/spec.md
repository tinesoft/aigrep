# Spec: aigrep v1

Status: ready-for-agent

Built from the [aigrep map](map.md) once every decision on it was resolved. The plan
(`docs/design/plan.md`) and the interactive prototype (`docs/design/Main.dc.html`) stay canonical
for every screen, glyph, colour, key and piece of copy. This spec doesn't restate them: it points at
them and records the decisions that shape the build. Vocabulary is from [`GLOSSARY.md`](../../GLOSSARY.md).

## Problem Statement

A developer who works with several AI coding harnesses (Claude Code, Codex CLI, Cursor, opencode,
Aider, …) builds up hundreds or thousands of sessions on disk. Every harness keeps them in its own
store, in its own format, in its own place. When the developer remembers "I fixed that rate limit
with an agent a few weeks ago", they can't find it: they don't remember which harness it was, which
project it was in, or how that harness lets them reopen it. Opening each harness's history one by
one is slow, and grepping the stores by hand means knowing 19 formats, some of them SQLite databases
held open by a running editor. The transcripts are also full of pasted API keys, so dumping them to
the terminal is risky.

## Solution

`aigrep` (with the short alias `aig`), run with `npx aigrep` and no install, indexes every session
of the 19 supported harnesses on the machine into one local, redacted index. The user can then:

- search all sessions at once, with free text, facets (harness, role, date, project, branch, model)
  and three match modes (literal, regex, fuzzy);
- browse the results grouped by harness, project or day, or as a split view, a project tree, a
  timeline, or a table of sources;
- read any transcript in a reader that jumps between hits;
- act on a hit: cd the shell into its project when aig exits, resume the session in its own
  harness, open the project in an editor or a new terminal pane, copy a path, prompt or code
  block, or export the session to Markdown;
- do the same searches headlessly, as plain text or JSON lines, for scripts.

aig is read-only (it never writes to a harness store), local-only (no network, except the model download
that enables semantic search, on explicit request), and redacts secrets
everywhere it shows or writes text unless the user asks to reveal one.

## User Stories

### Getting started

1. As a developer, I want to run `npx aigrep` without installing anything, so that I can try it on
   any machine in seconds.
2. As a developer, I want `aig` as a short alias of `aigrep`, so that I type less every day.
3. As a first-time user, I want a splash screen that shows indexing progress per harness and store,
   so that I can see aig finding my sessions.
4. As a first-time user, I want to press `esc` on the splash and start searching right away, so that
   I don't wait for a large first index.
5. As a user, I want results to include sessions as soon as they are indexed, so that the TUI is
   useful while indexing still runs.
6. As a returning user, I want aig to open the existing index straight away (under 150 ms) and
   rescan in the background, so that startup feels instant.
7. As a user, I want a start screen with a search box, suggested, saved and recent searches, and
   shortcuts to every layout, so that I always know where to begin.
8. As a user on macOS, Linux or Windows (x64 or arm64), I want a prebuilt binary, so that I never
   need a Rust toolchain.

### Searching

9. As a user, I want to type free text and see hits across every harness, so that I don't need to
   remember where a session happened.
10. As a user, I want the words I type to match a message containing all of them in any order, so
    that `rate limit` finds "limit the rate".
11. As a user, I want `"exact phrase"` to match only that phrase, so that I can be precise.
12. As a user, I want `-term` to hide every session that mentions the term, so that I can rule out
    work I'm not looking for.
13. As a user, I want facets `harness:`, `role:`, `after:`, `before:`, `project:`, `branch:` and
    `model:` with comma-separated values, so that I can narrow results quickly.
14. As a user, I want `-key:` to exclude facet values, so that I can drop, say, tool output.
15. As a user, I want `after:`/`before:` to accept durations (`7d`, `30d`) and ISO dates, so that
    dates are easy to type.
16. As a user, I want `tab` to cycle the match mode between literal, regex and fuzzy, so that I can
    switch without retyping.
17. As a user, I want regex mode to treat my free text as one pattern, so that patterns with spaces
    and colons work.
18. As a user, I want fuzzy mode for when I only half remember the words.
19. As a user, I want search to ignore case, with `(?-i)` to opt in to case-sensitive regex, so that
    I don't miss hits.
20. As a user, I want the query bar to highlight facet keys, valid values, invalid tokens and free
    text in different colours, so that I see mistakes as I type.
21. As a user, I want invalid tokens ignored rather than blocking the search, so that a typo doesn't
    empty the results.
22. As a user, I want an invalid regex to show `error` in the hit count and mark the query box, so
    that I know why nothing matched.
23. As a user, I want the semantic mode shown but disabled, with a toast explaining it comes in
    v1.1, so that I know it's planned. (Shipped in v1.1: the toast now gives the enable hint; see
    [the semantic search spec](../semantic-search/spec.md).)
24. As a user, I want results ranked by relevance, with recent sessions preferred on near-ties, so
    that the best and freshest match comes first.
25. As a user, I want to sort by relevance, newest or oldest, so that I can browse chronologically.
26. As a user, I want to group results by harness, project, day or not at all, so that I see them in
    the shape I'm thinking in.
27. As a user, I want queries under 3 characters to still work, so that short identifiers are
    searchable.
28. As a user, I want searches to finish in under 50 ms on 5,000 sessions, so that results update as
    I type.
29. As a user, I want to save a search (`ctrl-s`) and see recent ones, so that I can repeat common
    queries.

### Browsing layouts

30. As a user, I want a Results layout with group, session and hit rows, a relevance meter, and a
    context strip showing the messages around the selected hit, so that I can judge a hit without
    opening it.
31. As a user, I want to fold and unfold groups and sessions (`h`/`l`) and load more sessions per
    group (`l`), so that long result lists stay manageable.
32. As a user, I want `n`/`N` to jump between hits, so that I move fast.
33. As a user, I want a Split layout with facet checkboxes, a hit list and a live transcript, where
    toggling a facet rewrites the query text, so that I can filter by clicking and still learn the
    syntax.
34. As a user, I want a Tree layout (harness → project → session → hit) with a project panel that
    shows whether the folder still exists, its branch, its sessions and the available actions, so
    that I can work project by project.
35. As a user, I want a Timeline layout with sessions drawn as blocks on a 24-hour axis per day, so
    that I can find work by when I did it.
36. As a user, I want a Sources table of all 19 harnesses, with support level, store, session count,
    size, last indexed time and status, so that I know what aig can and can't read.
37. As a user, I want Sources to explain a harness's resume command (or why there isn't one) and any
    adapter warnings, so that I understand gaps.
38. As a user, I want to reindex one harness from Sources with `enter`, so that I can refresh it
    without a full rebuild.
39. As a user, I want a status bar with hits, sessions, projects and harness counts, index progress
    and freshness, and a read-only and redaction indicator, so that I always know the state.
40. As a user, I want every stat, row, chip, facet, mode and modal key to be clickable, so that I
    can use the mouse.
41. As a user, I want dark and light themes and three accents, remembered between runs, so that aig
    fits my terminal.
42. As a user, I want aig to degrade gracefully below 132×40 and say when the terminal is too small,
    so that it doesn't render garbage.
43. As a user, I want `?` to show every key and `:` to list every command by name, so that I can
    learn the tool and run a command whose key I forgot.

### Reading

44. As a user, I want a transcript reader with role glyphs, word-wrapped prose, collapsed tool
    calls, shell commands with output, coloured diffs and labelled code blocks, so that sessions are
    easy to read.
45. As a user, I want a hit map on the reader's edge and `n`/`N` to jump between hits in the
    session, so that I find the relevant part of a long session.
46. As a user, I want the reader header to show harness, project, branch, model, date, duration, id
    and the resume command (or the reason resume isn't available), so that I have the context.
47. As a user, I want a subagent session to show which session started it, so that I can find the
    parent.
48. As a user, I want very long messages truncated with a note that reveal shows the full text, so
    that the reader stays fast.

### Acting on a hit

49. As a user, I want `enter` to cd my shell into the session's project when aig exits, so that I'm
    back in the right folder.
50. As a user without the shell hook, I want aig to offer to add it to my rc file (zsh, bash, fish or
    pwsh), defaulting to my current shell, so that cd works next time.
51. As a user, I want aig to add the hook only once and never touch a hook I added myself, so that
    my rc file stays clean.
52. As a user running aig outside the hook, I want `enter` to copy the path and tell me why it
    couldn't cd, so that I'm never stuck.
53. As a user, I want `aig init <shell>` to print the hook, so that I can install it by hand.
54. As a user of an unsupported shell, I want `aig init` to tell me which shells are supported, so
    that I know to use copy instead.
55. As a user, I want `r` to show a resume modal with the exact command and folder, then resume the
    session in its harness in this terminal, so that I continue where I left off.
56. As a user, I want resume to leave my shell in the project folder afterwards, so that I can keep
    working there.
57. As a user, I want resume to check that the harness command is on `PATH` before leaving the TUI,
    so that I don't land on a "command not found".
58. As a user, I want sessions that can't resume to show why (on the key hint and as a toast), so
    that I know what to do instead.
59. As a user, I want `w` to open the project in a new tmux, zellij, Windows Terminal or WezTerm pane
    (or resume there), so that aig keeps running.
60. As a user, I want `e` to open the project in my editor, with GUI editors detached and terminal
    editors suspending the TUI, so that both kinds work.
61. As a user, I want `y` to copy the project path, `c` the nearest code block or diff, and `p` the
    nearest user prompt, so that I can reuse them.
62. As a user over SSH or in a devcontainer, I want copying to work through the terminal (OSC 52),
    so that the clipboard works anywhere.
63. As a user, I want `x` to export a session to Markdown with options for tool calls, shell output,
    redaction, bold hits and front matter, and a preview, so that I can share or archive it.
64. As a user, I want a session whose project folder was deleted shown as an orphan, still
    searchable, with an orphan modal offering to copy the path, to resume in `~` where the harness
    allows it, and to clean up with `npx aikill`, so that deleted projects don't strand their
    sessions.
65. As a user, I want sessions with no recorded project grouped under `(no project)` and not called
    orphans, so that I'm not told a folder was deleted when none was known.
66. As a user, I want aig to print a one-line summary when it quits (hits, sessions, what changed, a
    pending cd), so that I know what happened.

### Safety and privacy

67. As a user, I want aig never to write to any harness store, so that it can't corrupt my
    sessions.
68. As a user, I want SQLite stores read from a snapshot copy, so that a running editor is never
    locked or modified.
69. As a user, I want aig never to touch the network, except when I run `aigrep index --semantic` and
    confirm the model download, so that my sessions stay on my machine
    ([ADR 0004](../../docs/adr/0004-semantic-search-downloads-its-model-on-explicit-request.md)).
70. As a user, I want API keys, tokens and other secrets redacted before they reach the index and
    everywhere they're shown or written, so that nothing leaks into screenshots, exports or JSON.
71. As a user, I want to reveal a secret deliberately (with a warning modal), re-read from the
    original store, and have redaction return when I leave the session, so that I can recover a key
    I need.
72. As a user, I want exporting without redaction to warn me clearly, so that I don't write secrets
    by accident.

### Keeping the index current

73. As a user, I want the index to follow my stores, including deletions, so that results match
    what's on disk.
74. As a user, I want sessions created while aig runs to appear without restarting, so that the
    index is live.
75. As a user on a filesystem where watching fails, I want aig to fall back to polling and show that
    in Sources, so that freshness is honest.
76. As a user, I want `ctrl-r` to show the splash and reindex, and `aig index [--rebuild]` to do the
    same headlessly, so that I can force a refresh.
77. As a user upgrading aig, I want the index rebuilt automatically when its format or the
    redaction rules change, so that I never see stale or unredacted text.
78. As a user, I want a session duplicated across a harness's old and new stores shown once, so that
    results aren't doubled.
79. As a user, I want sessions one harness imported from another (Cline importing Claude Code) kept
    under both, so that each harness's history is complete.
80. As a user, I want subagent sessions searchable on their own and placed in their parent's project,
    so that a deleted worktree doesn't make them look orphaned.

### Harness coverage

81. As a user of any of the 19 supported harnesses, I want its sessions indexed with whatever
    roles, project, branch, model and timestamps its store records, so that it's first-class in
    search.
82. As a user of a harness whose store format changed, I want every store generation read and
    unknown schema versions reported as a warning rather than a failure, so that one bad file never
    hides a whole harness.
83. As a user of a harness with an encrypted store, I want those sessions counted and reported, not
    decrypted, so that aig stays honest and safe.
84. As an Aider user, I want sessions found in project folders under my configured roots, so that
    per-project history files are indexed.

### Headless CLI

85. As a scripter, I want `aig "<query>"` with `--harness`, `--role`, `--after`, `--project`,
    `--limit` and `--mode literal|regex|fuzzy` to print grouped plain text, so that I can search
    from scripts.
86. As a scripter, I want `--json` to print one JSON line per hit, with the same redaction, so that I
    can pipe results into other tools.
87. As a scripter, I want any invalid query token to exit 2 with an error on stderr, so that my
    script never silently gets broader results.
88. As a scripter, I want `aig --file <path>` to list sessions that touched a file, so that I can
    find the history of a file.
89. As a scripter, I want `aig sources [--json]` to list harnesses and their status, so that I can
    check coverage.
90. As a user, I want `aig mcp` and `aig index --semantic` to say they come in v1.1, so that I'm not
    confused by a missing command. (Both shipped in v1.1: see
    [the semantic search spec](../semantic-search/spec.md) and [the MCP server spec](../mcp-server/spec.md).)

### Configuration

91. As a user, I want my theme, accent, editor, new pane, project roots, saved searches and every
    other setting kept in `~/.aigrep/config.toml`, and a Settings screen (`s`) to change them, so
    that they persist and I can edit them by hand. `[ui]` holds `theme`, `accent`, `open_on`
    (`start`, `last`), `layout` (`results`, `split`, `tree`, `timeline`), `group_by` (`harness`,
    `project`, `day`, `none`) and `sort` (`relevance`, `newest`, `oldest`). `[index]` holds
    `watch` (the stores are followed live), `subagents` (subagent sessions show up) and
    `location` (`data`, `cache`: the platform dir the index lives in). `[privacy]` holds
    `redact`, `allow_reveal` and `history` (all on by default). `[actions] pane` is where `w` opens
    a new pane (`auto`, `tmux`, `zellij`, `wezterm`, `windows-terminal`, `off`).
92. As a contributor or test author, I want `AIGREP_HOME` to override both the config and index
    locations, so that tests and fixtures never touch my real data.

## Implementation Decisions

The decisions below come from the map's tickets. Each one links the ticket that holds the detail.

### Modules

Two crates (decided in [Scaffold workspace](issues/01-scaffold-workspace.md)):

- **`aigrep-core`** (library, no UI). Its public interface is the main test seam. Deep modules
  behind it:
  - **Model**: harness ids, support levels, roles, store descriptors, sessions, messages, hits. The
    exact type shapes are in the plan's *Data model*, decided in
    [Adapter trait and session model](issues/30-adapter-trait-and-session-model.md).
  - **Adapters**: one per harness, behind a small trait (`info`, `discover`, `read` into a sink of
    sessions and warnings), listed in a static registry in table order. Shared formats are plain
    modules (Cline-style tasks, the opencode database), with no adapter inheritance.
  - **Env**: home, data, config and editor directories and environment variables, injected.
    Adapters never read the real environment.
  - **Redaction**: about 30 rules plus an entropy check, run as an `aho-corasick` keyword prefilter,
    then candidate regexes, then entropy. Regexes are copied from gitleaks and ripsecrets (MIT,
    keep the notice), never trufflehog (AGPL). Output keeps the vendor prefix (`sk-…████████`).
    Details in [Secret redaction ruleset](issues/06-redaction-ruleset.md).
  - **Index**: SQLite with FTS5, rescan, watcher. Details below.
  - **Query**: parser, facet filtering, matching, ranking, hit ranges. Details below.
  - **Actions model**: resume argv building, rc-file detection, the shell hook text. These are
    pure, so the TUI and CLI only perform them.
- **`aigrep`** (binary): CLI (clap), TUI (ratatui + crossterm), config, theme, and the executor
  that performs side effects. It builds two binaries, `aigrep` and `aig`, over one shared `run()`.
  Theme, chrome, modal stack, hit-testing and scrolling are **ported by copy** from aikill
  ([ADR 0001](../../docs/adr/0001-standalone-repo-port-by-copy-from-aikill.md)).

### Core interface (the main seam)

The binary only uses `aigrep-core` through one facade, opened on an `Env`:

- open the index (creating or rebuilding it when the format changed);
- rescan everything or one harness, with a stream of `IndexProgress { done, total, harness }`
  events;
- run a query (text, match mode, sort, grouping) and get grouped results with hit ranges and
  normalised relevance;
- load a session's messages for the reader;
- reveal a session (re-read its store, unredacted);
- list sources (per-harness counts, size, last indexed, status, aggregated adapter warnings);
- look up sessions that touched a file.

### Index (from [Index design](issues/04-index-design.md))

- SQLite in WAL mode, `rusqlite` bundled. One writer thread holds the only write connection.
  Adapter threads (one per adapter) send sessions to it over a channel. It commits in batches,
  every ~250 ms or 500 sessions, and emits `IndexProgress` after each commit.
- Tables: store files (the rescan key: path, mtime, size), sessions, messages (redacted text, role,
  optional timestamp and model). An FTS5 `trigram` table (`case_sensitive 0`) with external content
  on messages. Indexed text is capped at 64 KB per message.
- **Redact before indexing.** The index never holds a secret.
- SQLite stores are read from a **snapshot copy** (`db`, `-wal`, `-shm`) made by the core in a temp
  dir under the data dir, only when the rescan key changed.
- Rescan unit: a store file. When its key changes, the adapter re-reads the whole file and the index
  rewrites only sessions whose content hash changed. The index **mirrors** the stores: deleted files
  and sessions leave it.
- Duplicate copies of a session are all kept, keyed by harness, id and store file. After each batch
  the highest-priority surviving copy is marked visible, and queries see only visible copies.
- A `notify` watcher on each store root while the TUI runs (debounced ~500 ms), falling back to
  polling the rescan keys every 30 s. Every 5 s it also checks for store roots that appeared since
  it started (a harness installed while aig runs), and starts watching them. The headless CLI does
  not watch.
- The schema version is kept in `PRAGMA user_version`. On a mismatch (including a redaction
  ruleset change), delete and rebuild. Never migrate.
- The TUI has its own read connection and re-runs the current query on each commit, debounced
  ~100 ms.

### Query (from [Query grammar and ranking](issues/31-query-grammar-and-ranking.md))

- Facets are parsed in every mode. Literal mode: terms ANDed within one message, `"…"` for a phrase,
  `-term` drops whole sessions. Regex mode: the rest is one pattern. Fuzzy mode: one nucleo pattern.
  A case option (`[search] case`: smart, ignore, exact) travels with the mode in the query input.
  Smart, the default, ignores case unless the text has a capital letter: per term in literal mode,
  per atom in fuzzy mode (nucleo's own smart case), over the pattern's literals in regex mode
  (escapes and classes like `\W` don't count). Exact mode checks the trigram index's case-folded
  candidates with a case-sensitive match. `(?-i)` and `(?i)` still work inside a regex.
- The parser produces typed tokens (facet key, valid value, invalid value or token, free text),
  which the query bar uses for highlighting.
- FTS5 finds and ranks candidates (`bm25()`). Regex mode prefilters with trigrams taken from the
  pattern. Queries under 3 characters scan. Hit ranges are computed in Rust for the current mode
  (`memchr`/`aho-corasick`, `regex`, `nucleo-matcher`), on one code path shared by the results, the
  reader and `--json`.
- A session's relevance is its best hit's score × `0.5 + 0.5·2^(−age_days/30)`. Groups are ordered
  by hit count. The relevance bar is normalised against the best result. When more than 10,000
  messages match (after facets), bm25 is skipped and the hit count stands in for the best hit's
  score, still weighted by recency (see [ADR 0002](../../docs/adr/0002-searches-cap-their-work-to-stay-within-the-50-ms-budget.md)).
- A TUI query caps its work to keep its budget. It returns the text of at most 20 hits per
  session (counts still cover every hit; the rest load when the session is opened). When it has to
  scan (short terms, regex, fuzzy) it reads at most 8 MB of message text, newest sessions first; a
  scan that stops there is **partial**: its hit counts are lower bounds, shown as "hits · partial".
  Headless queries are never capped (ADR 0002).
- Date facets use overlap semantics: `after:t` keeps sessions updated at or after t, `before:t`
  sessions started before t (a session spanning t matches both).
- A query with facets or `-term`s but no positive term lists every session they admit, without
  hits, ranked by recency alone (relevance = the recency weight).

### Adapters (from the research tickets and [Reconcile the adapter table](issues/29-reconcile-adapter-table.md))

- 19 harnesses. The plan's *Adapters* table summarises them. The per-harness research tickets
  (`issues/07`–`28`) hold the verified paths, formats and commands, and win over the prototype's mock
  data.
- Support level measures reading only. Resume is decided per session: from the store descriptor,
  which a session can only switch off (a subagent, for example).
- Sessions are keyed by harness and id. Aider's ids are synthetic. Subagents are their own sessions
  in their parent's project. Forks index only their own messages. Imported sessions stay under both
  harnesses. One role per message: adapters split mixed records in order.
- A parse error skips a record or a session, never the adapter. Unknown schemas, encrypted files,
  parse errors and unreadable stores become adapter warnings shown in Sources.
- Encrypted stores are never decrypted. Sunset harnesses get no adapter.
- Build them batched by store shape (JSONL/JSON files, VS Code `state.vscdb`, other SQLite,
  Markdown, protobuf), in support order: full, then partial, then experimental.

### Exit actions (from [Exit actions](issues/05-exit-actions.md))

- The TUI returns side effects as **values** (cd, resume, open pane, open editor, copy, append the
  hook, write an export file). A thin executor in the binary performs them. This is the TUI's test
  seam. The effects cover actions that leave the TUI or reach outside aigrep. `config.toml` is
  aigrep's own state: the App saves it in place and warns with a toast when it can't, and it may
  read files (such as checking the rc file for the hook) directly.
- cd: the `aig()` wrapper exports `AIGREP_CD_FILE`. aig writes the path there on exit, and only
  when the variable is set. The hook counts as active exactly when it is set. The rc gets an `eval`
  line, or a static block for npx-only users, appended once and never rewritten.
- Resume: split the template with shell-words rules, fill in placeholders per argument, check
  `argv[0]` on `PATH`, write the project to the cd file, then `exec` on Unix, or spawn, wait and
  pass the exit code through on Windows.
- What `enter` does is the `[actions] on_enter` setting (Settings spec): `cd` is the above, `copy`
  returns the copy effect and stays open, `print` quits and returns a print effect, performed after
  the TUI closes: the path alone on stdout, with no summary line. When stdout isn't a terminal
  (`cd "$(aig)"`), the TUI draws on the controlling terminal (`/dev/tty`, `CONOUT$`).
- Panes: `[actions] pane`. `auto` (the default) tries tmux, then zellij, then Windows Terminal,
  then WezTerm; a named one is the only one tried, and `w` says it's unavailable when it isn't
  running; `off` turns `w` off. Editors: config, `$VISUAL`,
  `$EDITOR`, then the platform opener. A known GUI editor is spawned detached. Anything else
  suspends the TUI.
- Clipboard: arboard, plus OSC 52 over SSH, with no display, on Linux always, and as a fallback.
- Shells: zsh, bash, fish and pwsh only.

### TUI

- Screens, modals, keys, glyphs, colours and copy are exactly as in the prototype and the plan
  (Start, Results, Split, Tree, Timeline, Sources, Reader, Splash, and seven modals). Port each from
  its `draw*()`. The prototype's screen-jump picker is a review tool and is omitted.
- An `App` state machine (ported from aikill's app model) takes key, mouse, tick and
  `IndexProgress` events, holds a modal stack, and renders one `draw_*` per screen. A hit-test list
  is rebuilt each frame for the mouse.
- Layout uses ratatui constraints so screens degrade below 132×40, with a "terminal too small"
  message under a minimum size.

### Headless CLI

- Same index and query engine as the TUI. Plain text is grouped like the Results layout. `--json`
  prints one JSON line per hit, with the fields of the data model (session key, project, title,
  branch, models, times, role, redacted text, ranges, relevance).
- Invalid tokens exit 2. `init <shell>` prints the wrapper, and an unsupported shell exits non-zero.
  `index [--rebuild]` runs one rescan and exits. `sources [--json]`. `mcp` and `index --semantic`
  print a v1.1 notice (replaced in v1.1 by [the semantic search spec](../semantic-search/spec.md)
  and [the MCP server spec](../mcp-server/spec.md)).
- The CLI never prints the TUI's exit summary and never watches.

### Configuration and locations

- Config in `~/.aigrep/config.toml`: `editor` and `project_roots` at the top level; `[ui]` `theme`,
  `accent`, `open_on`, `layout`, `group_by`, `sort`; `[search]` `mode`, `case`, `after`,
  `per_group`; `[index]` `watch`, `subagents`, `location`; `[privacy]` `redact`, `allow_reveal`,
  `history`; `[actions]` `pane`, `on_enter`; then `saved` and `recent` searches. Each setting reads
  on its own and is written only when it isn't its default. The Settings screen (`s`) changes them
  and previews the file (see the [Settings spec](../settings/spec.md)). Index in the platform data
  dir (`dirs`), or its cache dir with `[index] location = "cache"`, read once when the index is
  opened (a change applies at the next launch; the old index stays where it is). `AIGREP_HOME`
  overrides both. `[index] watch = false` stops the watcher and polling (live, from Settings);
  `[index] subagents = false` leaves subagent sessions out of TUI and headless results at query
  time, without touching the index.

### Packaging and release

- Already in place from [CI and release pipeline](issues/02-ci-release-pipeline.md) and
  [Provision publishing](issues/03-provision-publishing.md). Every artifact ships both executables.
  The first release (1.0.0) is cut manually with `workflow_dispatch` + `first_release` before the
  bootstrap npm token expires (~2027-01-09). npm then switches to trusted publishing.
- App icons: export the logo sheet to an icons folder (`.ico`, `.icns`, PNGs), then restore
  aikill's exe icon build step, the MSI icon entries and the bundle metadata.
- Docs: a root README with screenshots and a demo GIF (release archives pick it up), and
  CONTRIBUTING.

## Testing Decisions

A good test drives aig through one of the three seams below and checks what a user or script would
see: results, rendered frames, printed output, exit codes, side effects requested. It never asserts
on private functions, SQL or intermediate structs. Tests should survive a rewrite of the internals.

- **Seam 1: the `aigrep-core` facade, run against a fake home.** This is where most tests live.
  - Fixtures: one tree per harness under a fake home, copying the real layout, one folder per store
    generation, captured from real runs where possible and scrubbed (fake secrets that match the
    redaction rules).
  - Per adapter: an `insta` snapshot of the sessions it reads, and its warnings.
  - Redaction: every rule has a positive and a negative case (including the false-positive risks
    from the research), and the index is checked never to contain a planted secret.
  - Index: incremental rescan (only changed files re-read), deletions followed, duplicate copies
    resolving to one visible session, rebuild on version mismatch, streaming progress events.
  - Query: grammar per match mode, facets, `-term`, case, short-query scan, ranking order and
    recency, hit ranges. The parser is also tested on its own, as a pure function from text to
    tokens, because the query bar depends on its tokens.
  - **Read-only guard test:** copy every fixture, make it recursively read-only, run a full index
    through the real writer, and assert the tree's manifest (paths, sizes, mtimes, hashes) is
    unchanged and no file appeared. Runs on Linux, macOS and Windows CI.
  - **Performance:** a generated 5k-session fixture checks search under 50 ms and warm startup
    under 150 ms. These are developer-machine budgets: CI's shared runners multiply them by
    `AIGREP_PERF_TOLERANCE=2`, which still catches real regressions without flaking.
- **Seam 2: the TUI `App`, rendered with ratatui's `TestBackend` at 132×40.** Tests send key and
  mouse events to an `App` over a core opened on fixtures. They take an `insta` snapshot of each
  screen and modal (compared visually against the prototype), and assert on the side-effect values
  the App returns (`enter` on an active hook yields a cd, `r` yields a resume argv, and so on). The
  executor that performs effects gets only a smoke test.
- **Seam 3: the real binaries as subprocesses**, with `AIGREP_HOME` and a fake `HOME` pointing at
  fixtures. Headless search as plain text and `--json`, exit 2 on an invalid token, `init` per
  shell (and an unsupported shell), `index`, `sources`, `--file`, the v1.1 stubs.
- Prior art: the existing binary test (both binaries print the version, help names the invoked
  binary) is the model for seam 3. aikill's `insta` screen snapshots at 132×40 are the model for
  seam 2.
- `cargo clippy -D warnings` and `cargo test` gate CI on all three platforms.

## Out of Scope

- Shared crates with aikill (ruled out by ADR 0001). Code is copied instead.
- Semantic search (`aig index --semantic`) and `aig mcp`: v1.1. v1 only stubs them. Both shipped in
  v1.1, as specified in [the semantic search spec](../semantic-search/spec.md) and
  [the MCP server spec](../mcp-server/spec.md).
- Archive mode (keeping sessions after their harness deletes them): a v1.1 candidate.
- A `--path` filter in aikill: belongs to the aikill repo. The orphan modal offers plain
  `npx aikill`.
- A cd hook for cmd.exe, nu, elvish and xonsh: those shells get the copy fallback.
- Sunset harnesses (Gemini CLI, Roo Code, Amp, Windsurf Cascade): no adapter, not even for leftover
  sessions.
- Reading stores across WSL and Windows: each aig reads only the OS it runs on.
- Decrypting encrypted stores.
- Any network access other than the opt-in model download (ADR 0004), and any write to a harness
  store.

## Further Notes

- **UX gaps go to the design artifact first.** If building exposes a UX gap, change the design
  artifact first and sync it into the design folder only after the user confirms (see
  `docs/agents/design.md`). Don't redesign inside a ticket.
- **Known prototype divergence:** the prototype's literal search joins all free text into one
  substring. The spec follows [Query grammar and ranking](issues/31-query-grammar-and-ranking.md)
  (terms ANDed within a message). The mock's `rate limit` demo looks the same either way.
- **Unverified facts to check while building:** the redaction prefixes `sk-ant-oat01-` and `ya29.`
  came from memory, and ripsecrets' scorer may have an off-by-one bound. Grok Build 2.x's layout is
  provisional. Some partial-support stores rely on third-party readers.
- **Suggested build order** (the plan's milestones):
  1. core model, index, query, and three full adapters (Claude Code, Codex CLI, opencode) with
     fixtures;
  2. TUI chrome, Start, Results, Reader;
  3. actions;
  4. the other layouts, splash, watcher;
  5. the remaining adapters;
  6. headless CLI, packaging and README.

  `/to-tickets` should cut tracer bullets through these rather than layer by layer.
