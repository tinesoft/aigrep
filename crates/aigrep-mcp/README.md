# aigrep-mcp

The MCP server for [aigrep](https://github.com/tinesoft/aigrep): it lets your AI coding tools search and
read your past AI coding sessions, across every harness on your machine, from the same local,
redacted index as the `aigrep` TUI and headless CLI.

It is a stdio server. Run it through npm, or install it from source:

```sh
npx -y @aigrep/mcp
cargo install aigrep-mcp     # then run `aigrep-mcp`
```

`--version` and `--help` are its only flags. stdout carries only MCP frames; logs go to stderr.
The setup for Claude Code, Codex, Copilot CLI, OpenCode, Claude Desktop, VS Code and Cursor is in
the main README, under
[Use it from your agent](https://github.com/tinesoft/aigrep#use-it-from-your-agent).

## Tools

Four tools, all marked `readOnlyHint`, `idempotentHint`, not destructive and not open-world. Each
result has readable text plus `structuredContent` that matches the tool's `outputSchema`.

Every Session is named by a **session reference**, `"<harness code>:<session id>"` (for example
`cla:3f2a9c1e-…`). Every list gives it, with the Session's project, branch, models, dates, whether it
is `removed`, and its `resume` command (or `null` and `resumeOff`, the reason it has none). A removed
Session, one its harness no longer keeps, can still be found and read, but has no `resume` command.

| Tool                | What it does                                                                                |
| ------------------- | ------------------------------------------------------------------------------------------- |
| `search_sessions`   | aigrep's search: free text plus filters, ranked Sessions with their best Hits               |
| `read_session`      | a Session's Messages, a page at a time                                                      |
| `sessions_for_file` | the Sessions that read, edited or mentioned a file, newest first (as `aigrep --file`)       |
| `list_sources`      | every harness: support level, where its stores live, sessions, size, last indexed, warnings |

### `search_sessions`

- `text`, with `mode`: `literal` (the default: every term in one Message, `"…"` for a phrase,
  `-term` to drop Sessions), `regex`, `fuzzy` or `semantic` (by meaning, blended with word
  matching). Empty or absent lists Sessions without Hits.
- `semantic` works once you have run `aigrep index --semantic`; the tool's description offers it
  only then. Without it, the tool asks the AI coding tool to ask you to run that command: the server
  never downloads the model. A semantic search first embeds any new Messages, and each Hit gives
  its `similarity` (0–1).
- Filters, all combined with AND: `harness` (codes, as `list_sources` gives them), `role`
  (`user`, `agent`, `tool`, `shell`, `diff`, `code`), `after` and `before` (`12h`, `7d`, `2w`, or a
  date), `project` (a path, or `"."` for the repo the server runs in), `branch`, `model`, `removed`
  (`true` for only removed Sessions, `false` to leave them out; absent, both). With neither `after`
  nor `before`, your default range (`[search] after` in `config.toml`) applies.
- Filters have their own inputs: a token in `text` that reads as a filter but doesn't parse (say
  `after:soon`) is refused with a hint. Put it in double quotes to search it as text.
- `sort`: `relevance` (default), `newest` or `oldest`. `limit` (default 10, max 50 Sessions),
  `offset`, and `hitsPerSession` (default 3, max 10).
- Each Hit gives its `msgIdx` (pass it to `read_session`), its Role, time, model, and its Message
  cut to 600 characters around the first match, with the matches as character ranges. A big page
  cuts Hits shorter: see [Known limits](#known-limits).

### `read_session`

- `session` (a session reference, required), `offset` (a Message index, default 0: pass a Hit's
  `msgIdx` minus a few to read around it), `limit` (default 50, max 200), `role` (only these Roles).
- Each Message's text is capped at 4,000 characters (`truncated: true` when cut). A page can end
  before `limit` (see [Known limits](#known-limits)); follow `truncated` and the footer's `offset`
  for the next one.

### `sessions_for_file`

- `path` (required): absolute, `~/…`, or relative to the repo the server runs in. A recorded path
  matches when it ends with this one. `limit` (default 20, max 100) and `offset`.

### `list_sources`

No input. The same data as `aigrep sources --json`.

### Paging, freshness and errors

- Lists give `total`, `offset` and `truncated`, and their text ends with
  `N more: call again with offset=…`.
- Every result carries `indexedAt` (when the last rescan finished) and `indexing`. The server
  rescans in the background at startup and before a call when the last rescan is over 30 s old,
  waiting at most 2 s: if it is still running, the call answers anyway with `indexing: true` and
  the text starts "⚠ aigrep is still indexing; results may be incomplete."
- A bad argument (an invalid regex, `before` earlier than `after`, an unknown harness code or Role,
  a malformed or unknown session reference) gives an `isError` result with a hint for fixing the
  call. No error ever quotes transcript text.
- When the index needs a rebuild that would drop removed Sessions, or ones in a Store it can't read now
  (after an aigrep upgrade, say), or is
  too damaged to tell, the server leaves it as it is and every tool gives an `isError` result asking you
  to run `aigrep` in a terminal, which asks before it rebuilds. The next call then works, without a restart.
- `search_sessions` and `sessions_for_file` leave out the Session that is calling the server, when
  the host says which one it is (Codex, opencode, Copilot in VS Code through the call's `_meta`;
  Claude Code, goose, Qwen Code and Copilot CLI through the environment), so your AI coding tool
  doesn't find the conversation it is in. `read_session` still reads it by reference.

## The `recall` prompt

`recall` takes a `topic` and an optional `project` (`"."` for the current one). It tells the AI coding tool
to:

1. search with `search_sessions`, by meaning (`mode: semantic`) once semantic search is enabled
   (again with `mode: fuzzy` if nothing is found);
2. read the top 1–3 Sessions around their Hits with `read_session`;
3. summarise what was tried and decided, citing each Session's reference and date;
4. end with each Session's `resume` command, for you to run. It never runs one itself.

In Claude Code it is `/mcp__aigrep__recall`.

## Read-only

The server writes nothing but the index: never a harness store, never `config.toml`. It never
resumes a session, changes directory, opens an editor or a pane, copies or exports. It makes no
network calls.

## Redaction

API keys, tokens and passwords are redacted before they reach the index, so every tool returns
redacted text. The server has no way to reveal a secret: only the TUI's `R` does that, on your
screen.

## Known limits

MCP hosts put every result into the model's context, so each result stays under 40,000 characters of
text and 150,000 characters in all, even at the largest `limit` on an index of 5,000 Sessions. To stay
under that, the server cuts text in these places:

| Where                   | Limit                                                                                                                                                     |
| ----------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `search_sessions` Hits  | Each Hit's `text` keeps 600 characters around its first match. A page's Hits share 30,000 characters: past 50 Hits on a page, each gets less, down to 60. |
| `search_sessions` text  | Each Hit line shows up to 120 characters. A page's Hit lines share 16,000 characters, down to 30 each.                                                    |
| `read_session` Messages | Each Message's `text` is capped at 4,000 characters, with `truncated: true` when cut.                                                                     |
| `read_session` pages    | Besides `limit`, a page ends before 25,000 characters of Message text. Its first Message always fits, so paging always moves forward.                     |

Nothing is lost for good: read a cut Hit in full with `read_session` at its `msgIdx`, and follow
`truncated` and `offset` to page on. Only a Message longer than 4,000 characters can't be read in full
through the server; open it in the `aigrep` TUI.

## License

[MIT](https://github.com/tinesoft/aigrep/blob/main/LICENSE)
