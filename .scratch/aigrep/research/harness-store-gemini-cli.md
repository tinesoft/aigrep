# Harness store: Gemini CLI (`gem`)

Research for `.scratch/aigrep/issues/09-harness-store-gemini-cli.md`. Researched 2026-12-10.

## Sources

Everything below comes from the upstream repo `google-gemini/gemini-cli`. I read `main` at commit
[`81ea1a3`](https://github.com/google-gemini/gemini-cli/tree/81ea1a3773fed80923b76216932029b870e5c81b)
(2026-12-10, `0.75.0-nightly`). The latest stable tag is `v0.73.0` (2026-12-08). I also read the
git history for when each format change shipped. Short names used below (all under `packages/`):

| Short name | File |
|---|---|
| `types` | [`core/src/services/chatRecordingTypes.ts`](https://github.com/google-gemini/gemini-cli/blob/81ea1a3773fed80923b76216932029b870e5c81b/packages/core/src/services/chatRecordingTypes.ts): the on-disk schema |
| `recorder` | [`core/src/services/chatRecordingService.ts`](https://github.com/google-gemini/gemini-cli/blob/81ea1a3773fed80923b76216932029b870e5c81b/packages/core/src/services/chatRecordingService.ts): the writer and the reference reader |
| `storage` | [`core/src/config/storage.ts`](https://github.com/google-gemini/gemini-cli/blob/81ea1a3773fed80923b76216932029b870e5c81b/packages/core/src/config/storage.ts): builds the paths |
| `registry` | [`core/src/config/projectRegistry.ts`](https://github.com/google-gemini/gemini-cli/blob/81ea1a3773fed80923b76216932029b870e5c81b/packages/core/src/config/projectRegistry.ts): maps slugs to paths, writes `.project_root` |
| `paths` | [`core/src/utils/paths.ts`](https://github.com/google-gemini/gemini-cli/blob/81ea1a3773fed80923b76216932029b870e5c81b/packages/core/src/utils/paths.ts): `homedir()`, `GEMINI_CLI_HOME`, `getProjectHash` |
| `cliSession` | [`cli/src/utils/sessionUtils.ts`](https://github.com/google-gemini/gemini-cli/blob/81ea1a3773fed80923b76216932029b870e5c81b/packages/cli/src/utils/sessionUtils.ts): lists sessions and resolves `--resume` |
| `cliConfig` | [`cli/src/config/config.ts`](https://github.com/google-gemini/gemini-cli/blob/81ea1a3773fed80923b76216932029b870e5c81b/packages/cli/src/config/config.ts): the `--resume` flag |
| `docs` | [`docs/cli/session-management.md`](https://github.com/google-gemini/gemini-cli/blob/81ea1a3773fed80923b76216932029b870e5c81b/docs/cli/session-management.md) |
| `README` | [`README.md`](https://github.com/google-gemini/gemini-cli/blob/81ea1a3773fed80923b76216932029b870e5c81b/README.md) |

Starting point: aikill's
[`agent-path-gemini.md`](https://github.com/tinesoft/aikill/blob/develop/.scratch/aikill/research/agent-path-gemini.md).
I re-checked its path claims against the source and they still hold. One correction is in "Other
files" below: aikill said `logs.json` was not in the source, but it is.

No local store exists in this environment (`~/.gemini`, `~/.cache/.gemini` and `/mnt/c/Users` are
all absent), so nothing here was checked against a real disk.

## Is "legacy" right?

**Yes.** Google's own README says that on **June 18, 2026**, free individual access and Google AI
Pro/Ultra plans moved to **Antigravity CLI** (`agy`). Gemini CLI is now aimed at organisations on
Gemini Code Assist Standard/Enterprise, "plus legacy paid API / Vertex keys". It is "not optimized
for Gemini 4+" (`README`).

It is still maintained, though. `v0.73.0` was released on 2026-12-08 and nightlies keep landing.
So a user can still create new `gem` sessions. "Legacy" describes how Google positions the tool,
not frozen data.

- The Antigravity CLI migration guide
  ([gcli-migration](https://antigravity.google/docs/cli/gcli-migration)) covers extensions, global
  config, tokens, skills, rules and MCP. **It does not mention chat sessions.** So we cannot assume
  Antigravity imports or removes `~/.gemini/tmp/*/chats`. Old `gem` sessions most likely stay
  where they are, though no source says so.
- Antigravity CLI shares the `~/.gemini/` root (for example `~/.gemini/GEMINI.md` and
  `~/.gemini/config/mcp_config.json`, per the same guide). The `gem` adapter must therefore only
  claim `~/.gemini/tmp/<slug>/chats/` and must not treat all of `~/.gemini` as its own. That
  matters for the `agy` adapter (issue for `agy`), which plan.md places under `~/.gemini/antigravity/`.

## Store location

There is one root on every OS: `<home>/.gemini`. Here `<home>` is `$GEMINI_CLI_HOME` if it is set,
otherwise Node's `os.homedir()` (`paths` `homedir()`, `storage` `getGlobalGeminiDir()`). If no home
directory can be resolved, the CLI falls back to `os.tmpdir()/.gemini`.

| OS | Session store |
|---|---|
| Linux | `~/.gemini/tmp/<slug>/chats/` |
| macOS | `~/.gemini/tmp/<slug>/chats/`. Also `~/.cache/.gemini/tmp/<slug>/chats/` when run under the Seatbelt sandbox (see below) |
| Windows | `%USERPROFILE%\.gemini\tmp\<slug>\chats\` |
| WSL, Windows-side store | `/mnt/c/Users/<user>/.gemini/tmp/<slug>/chats/` (an inference from the Windows path; no source covers WSL) |
| Override | `$GEMINI_CLI_HOME/.gemini/tmp/<slug>/chats/` |

- **Seatbelt sandbox.** When `SANDBOX=sandbox-exec` (macOS Seatbelt), the *runtime* dir moves to
  `<home>/.cache/.gemini`. Chats, `projects.json` and `history/` then live under
  `~/.cache/.gemini/tmp/...` (`storage` `getGlobalRuntimeDir()`). aigrep should scan both roots.
- **Docker/Podman sandbox.** A source comment says the container gets "an ephemeral directory" at
  the global gemini dir. So sessions from container-sandboxed runs may never reach the host. This
  comes from a comment only; I did not verify it.
- **Project-local `<project>/.gemini/`** holds config, commands and skills only. **There is no
  project-local session store.**

### Directory names (`<slug>`)

- **Current (since `v0.29.0`, PR #17901 "Shorten temp directory", 2026-02-06):** a readable slug
  made from the project folder's basename. It is lower-cased, each character outside `a-z0-9`
  becomes `-`, and collisions get a numeric suffix such as `my-app-1` (`registry` `slugify`).
- **Before `v0.29.0`:** `sha256(projectRoot)` as 64 hex characters. The CLI renames the old
  directory to the slug the next time it opens that project (`storage` `performMigration`).
  Projects that were never reopened keep their **hash-named directories**, and aigrep must handle
  both kinds.
- Inside `chats/`:
  - Main sessions are `session-<YYYY-MM-DDTHH-MM>-<first 8 chars of sessionId>.jsonl`. A
    `-<n>-` collision index can appear before the short id (`recorder` `doInitialize`). The
    timestamp is UTC and taken from `toISOString()`.
  - **Before `v0.39.0`** (PR #23749, 2026-04-09) the files were `session-*.json`.
  - **Subagent sessions** are `chats/<parentSessionId>/<subagentSessionId>.jsonl`, in a
    subfolder and without the `session-` prefix.
- **Ignore** files ending `.tmp-<pid>` (temporary atomic-rewrite files) and `.unreadable-<ms>`
  (backups of corrupt files) (`recorder` `rewriteConversationFile`). The safe glob is
  `tmp/*/chats/session-*.json` plus `tmp/*/chats/session-*.jsonl`, with an optional
  `tmp/*/chats/*/*.jsonl` for subagents.

### Recovering the project path (and spotting orphans)

The session file does **not** store the project path. It only stores `projectHash` =
`sha256(path.resolve(cwd))` as hex, from `paths` `getProjectHash` and `recorder` constructor. aigrep
should resolve it in this order:

1. **`tmp/<slug>/.project_root`**: a plain-text file holding the project path (`registry`
   `ensureOwnershipMarkers`). On **Windows the stored path is lower-cased** (`normalizePath`), so
   its original letter case is lost.
2. **`<root>/projects.json`**: `{"projects": {"<normalized abs path>": "<slug>"}}`. Invert this map.
3. **Hash-named directories (before `v0.29.0`)** have neither of the above. Compare the
   `projectHash` against `sha256` of candidate paths, for example paths other adapters already
   found. Otherwise mark the project unknown.

On POSIX, the check `sha256(.project_root contents) == projectHash` can confirm a match. On Windows
it fails because the marker is lower-cased. Mark the session an orphan when `!exists(project)`,
case-folding on Windows.

## Format and schema

**JSONL, append-only, one file per session** (written by `recorder`; types in `types`). Older
`.json` files hold a single `ConversationRecord` object, and the reader still accepts them
(`parseLegacyContentFallback`). **There is no schema version field.** The only exception is
`memoryScratchpad.version: 1`, which aigrep does not need. The format changed in two steps:
whole-file `.json` → JSONL (`v0.39.0`), then the delta records `$patch`/`$rewindTo` (`v0.64.0`,
PR #29568, 2026-10-01).

Each line is one of these record kinds. The reference reader is `createJsonlRecordAccumulator`:

| Line shape | Meaning | What aigrep should do |
|---|---|---|
| `{sessionId, projectHash, startTime, lastUpdated, kind?, directories?, summary?}` (has no `type`/`id`) | Metadata header (first line) | Merge into the session metadata |
| `{id, timestamp, type, content, ...}` | `MessageRecord`. **The same `id` is appended again each time the message changes** (for example when tokens or tool results arrive) (`pushMessage`) | Upsert by `id`. The last line wins and the first-insert order is kept |
| `{"$set": {...}}` | Metadata update, for example `lastUpdated`, `summary`, `directories`. An older form also carried a full `messages` array, which **replaces** all messages | Merge. If it has `messages`, reset the message map |
| `{"$patch": {id?, content?, toolCalls?, updates?, removeIds?, orderIds?}}` | Delta edit to earlier messages (since `v0.64.0`) | Apply: replace content, set `toolCalls[].result`, delete ids, reorder |
| `{"$rewindTo": "<msgId>"}` | The user rewound (`/rewind`) | Drop that message and every message after it. If the id is unknown, drop all |

A session is valid only if `sessionId` and `projectHash` are both present. Skip lines that fail to
parse, as the CLI itself does. This also covers a torn last line while the CLI is still writing.

**Duplicate sessions:** when the CLI resumes a legacy `.json` session, it writes a new
`<same name>.jsonl` next to it and **does not delete the `.json`** (`recorder` `doInitialize`; no
unlink). So two files can share one `sessionId`. Deduplicate by `sessionId` and keep the newest
`lastUpdated`, which is what the CLI's `resolveSessionById` does.

### MessageRecord

- `type` is one of `user`, `gemini`, `info`, `error` or `warning`.
- `content` and `displayContent` are a `@google/genai` `PartListUnion`: a string, one `Part`, or an
  array of `Part`s. A `Part` can be `{text, thought?}`, `{functionCall}`, `{functionResponse}` or
  `{inlineData}`.
- `gemini` messages may also have:
  - `model` (string)
  - `tokens {input, output, cached, thoughts?, tool?, total}`
  - `thoughts[] {subject, description, timestamp}`
  - `toolCalls[]`. Each entry has `{id, name, args, result?, status, timestamp, displayName?,
    description?, resultDisplay?, agentId?}`.
- `resultDisplay` can be a string, a `FileDiff {fileDiff, fileName, filePath, originalContent,
  newContent, diffStat?, isNewFile?}`, an `AnsiOutput` (lines of `{text, bold, ...}` tokens), or
  todo, grep, ls or read-many shapes
  ([`tools.ts`](https://github.com/google-gemini/gemini-cli/blob/81ea1a3773fed80923b76216932029b870e5c81b/packages/core/src/tools/tools.ts)).

**Watch out:** tool *responses* are also recorded as `type: "user"` messages whose parts are
`functionResponse` (`geminiChat.ts`, the `recordSyntheticMessage('user', …)` call). Do not show
these as the user's own words. The same goes for `user` text that starts with `<session_context>`
or `<hook_context>`, which is injected context. The CLI's own `isIgnoredUserContent` also skips
`/…` slash commands and `?…` help queries.

## Mapping to aigrep's `Session` and `Message`

### Session

| Field | Source | Notes |
|---|---|---|
| `id` | `sessionId` | A UUID |
| `project` / `project_exists` | `.project_root`, then `projects.json`, then hash matching | See "Recovering the project path" |
| `branch` | **None** | **Not recorded.** No git branch appears in the session files or the recorder (I checked; sources are silent). Leave it `None`. Do not fill it from the project's current `HEAD`, which would be misleading |
| `model` | `model` from the last (or most common) `gemini` message | Recorded per message, not per session. A session can switch models |
| `started` | `startTime` (ISO-8601 UTC) | |
| `duration` | `lastUpdated − startTime` | Wall-clock span, not active time |
| `source_path` | The `.jsonl`/`.json` file | |

The `summary` field (an AI-generated title) is useful as the session's display name, which is
what the CLI shows (`cliSession`).

### Message

| aigrep role | Gemini source |
|---|---|
| user `▸` | `type:"user"` with text parts. Exclude `functionResponse` parts and text starting `<session_context>` or `<hook_context>`. Treat `/cmd` and `?` text as user messages or drop them, a product choice |
| agent `◇` | Text parts of `type:"gemini"` where `thought` is not true. Thoughts are optional and could be skipped or folded in |
| code `‹›` | Fenced code blocks inside agent text. aigrep has to extract them; there is no separate field |
| shell `$` | A `toolCalls[]` entry with `name == "run_shell_command"`. The command is `args.command`. Output is in `result[].functionResponse.response.output`, as text `Output: …\nExit Code: n` (`shell.ts`), and/or in `resultDisplay` (a string or `AnsiOutput`) |
| diff `±` | A `toolCalls[]` entry with `name` `replace` or `write_file` whose `resultDisplay` is a `FileDiff`. Use `fileDiff` (a unified diff) and `filePath` |
| tool `⚙` | Any other `toolCalls[]` entry: `read_file`, `grep_search`, `glob`, `list_directory`, `web_fetch`, `google_web_search`, MCP tools and so on (`definitions/base-declarations.ts`). Show `displayName`/`description` and `args` |
| (skip) | `info`, `warning` and `error` records (UI notices), and `user` messages that only hold `functionResponse` parts (they duplicate `toolCalls[].result`) |

- **`files_touched`:** take `args.file_path` from `read_file`, `write_file` and `replace`, and
  `resultDisplay.filePath` from `FileDiff` results.
- **Timestamps:** messages have `timestamp`, and each tool call has its own `timestamp`.
- **Ordering:** a single `gemini` record can hold text **and** several tool calls. Expand it into
  one agent message followed by one message per tool call, in array order.

## Resume

```sh
cd <project> && gemini --resume <full-session-uuid>
```

- `--resume` (alias `-r`) accepts `latest`, nothing (which means latest), a 1-based index, or a
  **full UUID** (`cliConfig`, `docs`). The flag dates from PR #10719 (2025-11-10).
- **It must be run from the project directory.** The lookup only scans
  `getProjectTempDir()/chats`, and the project is taken from `cwd` (`cliSession` `findSession`;
  `targetDir: cwd` in `cliConfig`). Run anywhere else, it fails with "invalid session identifier".
  aigrep's `r` must `cd` to `project` first. It cannot resume an orphan.
- It needs an **exact full UUID**. The 8-character short id that `--list-sessions` prints is not
  accepted by `findSession`.
- **Subagent sessions** and sessions **with nothing to resume** cannot be resumed. The second kind
  means startup-only sessions, or sessions holding only slash commands or context
  (`getAllSessionFiles`). aigrep should index subagent sessions under their parent, or skip them,
  and set `resume = None` for both kinds.
- `--session-file <path>` *imports* a copy under a **new** session id, so it does not resume.
  `--session-id` starts a new session. Neither is a resume path.

## Read-only safety

- Chat files are plain files written with `fs.appendFileSync`. A rare repair is a temp-file write
  plus `rename`. **There are no locks, WAL or database.** Reading while the CLI runs is safe. A
  partial last line can appear, so skip lines that fail to parse.
- `projects.json` is updated under **`proper-lockfile`**, which creates a `projects.json.lock`
  directory (`registry`). aigrep must only `read()` it and never take that lock.
- Avoid anything that would make the CLI write. Never run `gemini` to list sessions, because
  `Storage.initialize()` migrates directories and writes markers. Read the files directly.
- **Retention:** by default the CLI **deletes sessions older than 30 days** (`general.sessionRetention`,
  `docs`). The watcher must handle files disappearing. Old sessions survive only in aigrep's own
  index, if that index keeps them; that is a product decision.

## Other files under `tmp/<slug>/` (not sessions)

- `logs.json` (written by [`logger.ts`](https://github.com/google-gemini/gemini-cli/blob/81ea1a3773fed80923b76216932029b870e5c81b/packages/core/src/core/logger.ts)):
  a JSON array of `{sessionId, messageId, timestamp, type:"user", message}`, user prompts only.
  **This corrects the aikill note:** the file does exist in the current source. It is redundant
  with the chats, so skip it, or use it as a fallback for user prompts.
- `checkpoint-<tag>.json` (`/resume save <tag>`, formerly `/chat save`): `{history: Content[],
  authType?}`. These are named snapshots in raw genai `Content` format, not separate sessions.
  Skip them for the MVP.
- `checkpoints/`, `logs/`, `plans/`, `tracker/`, `memory/`, `shell_history`: skip all of these.

## Support level

**Recommend `full`, which matches plan.md.** The reasons:

- The format is JSONL with a first-party TypeScript schema.
- The writer is open source.
- Every `Session` field is available except `branch`.
- Resume by id works, run from the project directory.

Caveats to show in the Sources view:

- There is no schema version, so detect the format by shape.
- Three formats exist side by side: hash directories with `.json`, slug directories with `.json`,
  and slug directories with `.jsonl` plus `$patch` records.
- `branch` is always empty.
- Sessions expire after 30 days by default.

## Fixture plan

No real store was available here, so the fixtures must be generated. Option A gives the most
faithful files:

- **A (recommended).** In a throwaway project, run the current stable Gemini CLI with a test API
  key and `GEMINI_CLI_HOME=$(mktemp -d)`, so the real `~/.gemini` is never touched. Prompt it to
  1. answer with a fenced code block,
  2. run `ls` (shell),
  3. `replace` a line in a file (diff), and
  4. `read_file` (tool).

  Then `/rewind` once. Copy `.../tmp/<slug>/{.project_root,chats/}` and `projects.json`, and
  replace the home path and any secrets.
- **B (hand-written, add alongside A).** Small hand-written files built from the `types`
  interfaces:
  1. `hash-dir/<64hex>/chats/session-…json`: the single-object format from before `v0.39.0`, with
     no `.project_root`.
  2. `slug-dir/chats/session-…jsonl`: covers every role, a repeated `id` upsert, a `$set`, a
     `$patch` with `toolCalls` results, a `$rewindTo`, and a torn last line.
  3. The same `sessionId` as both `.json` and `.jsonl`, to test deduplication.
  4. `chats/<parentId>/<subId>.jsonl` with `kind:"subagent"`.
  5. A `.project_root` pointing to a missing path, so the session is an orphan.
  6. Stray `*.tmp-123` and `*.unreadable-1` files that the adapter must ignore.

## How this differs from plan.md and the mock

| Item | plan.md / mock | Verified |
|---|---|---|
| Label "(legacy)" | Yes | Accurate: Google moved consumer users to Antigravity CLI on 2026-06-18. The tool is still maintained for enterprise, so new sessions still appear |
| Store (mock `~/.gemini/tmp/*/chats`) | `~/.gemini/tmp/*/chats` | Correct but incomplete. Add `$GEMINI_CLI_HOME`, the `~/.cache/.gemini/tmp/*/chats` Seatbelt root, the `session-*.json` legacy files, the hash-named dirs, and the subagent subfolders |
| Resume (mock `gemini --resume {id}`) | "verify" | Correct only when **run from the project directory** with the **full UUID**. Not possible for subagent sessions, sessions with nothing to resume, or orphans |
| Support | full | Agree: full |
| Mock session `branch: 'main'` | Shows a branch | **Gemini CLI does not record branches.** It should show as empty |
| Mock session `model: 'gemini-2.5-pro'` | Per session | Recorded per message. Derive the session value |

## Open questions and silent sources

- **WSL:** no source mentions it. The Windows-side path is inferred.
- **Docker-sandbox persistence:** based on a code comment only, not verified.
- **Antigravity CLI and old sessions:** the migration docs do not say whether `agy` reads, imports
  or deletes `gem` chats.
- **Why tool responses are recorded as `user` messages** is not documented anywhere; it is clear
  only from the code.
