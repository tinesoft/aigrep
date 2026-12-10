# Harness store: Roo Code (`roo`)

Answers `.scratch/aigrep/issues/22-harness-store-roo-code.md`. Researched 2026-12-10.

## Sources

Primary sources only. Source paths are relative to each repo root at the commit given.

- **Roo Code source**: `github.com/RooCodeInc/Roo-Code` @ `b867ec9145750d0ae1ff7f02d35406e9bf2a0b16`
  (2026-05-15, extension `src/package.json` version **3.53.0**, CLI `apps/cli` version 0.1.17).
  Cited below as `roo:<path>`.
- **Older Roo tags** (raw file at the tag): `v3.0.0` and `v3.8.0` / `v3.11.0` `src/core/Cline.ts`, for the
  task id format.
- **Roo docs**: `roo:apps/docs/docs/features/settings-management.md` (the docs site source, in the repo).
- **Roo changelog**: `roo:CHANGELOG.md`.
- **GitHub API** `GET /repos/RooCodeInc/Roo-Code`: `"archived": true`, `"pushed_at": "2026-05-15T18:08:47Z"`.
- **Cline source**, for comparison: `github.com/cline/cline` @ `271201e0432e841a32e04ed4b00ee95d75cf7624`
  (2026-12-09). Cited as `cline:<path>`.

No real Roo store was found on this machine (no `rooveterinaryinc.roo-cline` folder under
`~/.vscode-server/data/User/globalStorage/`, no `~/.vscode-mock`), so nothing below is checked against
real data.

## Project status (read first)

The upstream repo is **archived** (GitHub API, above) and its last release, 3.53.0, says the original team
moved to Roomote and "a community team has stepped up to carry Roo Code forward" (`roo:CHANGELOG.md`,
3.53.0). The sources do not name the successor repo or say whether it keeps the extension id or the
storage layout. Treat 3.53.0 as the last verified schema; the adapter should flag unknown future shapes
with a warning, as `plan.md` says.

## Two products, two stores

Roo ships two things that write sessions (Roo calls them **tasks**; in aigrep each task is a **session**):

1. **The VS Code extension** `RooVeterinaryInc.roo-cline` (`roo:src/package.json`: `"publisher":
   "RooVeterinaryInc"`, `"name": "roo-cline"`). This is what nearly all users have. Nightly build: id
   `RooVeterinaryInc.roo-code-nightly` (`roo:apps/vscode-nightly/package.nightly.json`, and the
   `roo-cline` to `roo-code-nightly` substitution in `roo:apps/vscode-nightly/esbuild.mjs`). Both are
   published to the VS Code Marketplace and Open VSX (`roo:.github/workflows/marketplace-publish.yml`
   uses `OVSX_PAT`), so they also run in Cursor, Windsurf, VSCodium and similar forks.
2. **The Roo CLI** `roo` (`roo:apps/cli`, package `@roo-code/cli`). It runs the same extension bundle on a
   VS Code shim and writes the **same task layout** to a different root.

## Store location

### Extension

The store root is the extension's VS Code `globalStorageUri`, unless the user set a custom path.
`getStorageBasePath()` returns `roo-cline.customStoragePath` if it is set and writable, otherwise the
default `globalStoragePath` (`roo:src/utils/storage.ts`). Tasks live in `<root>/tasks/<taskId>/`
(`getTaskDirectoryPath`, same file).

Default roots. VS Code puts `globalStorage/<publisher.name lowercased>/` under the editor's user-data
dir. **Roo's sources do not spell these paths out**; they follow from VS Code's layout, and match the
mock's `…/rooveterinaryinc.roo-cline/tasks`.

| OS | default store root |
|---|---|
| macOS | `~/Library/Application Support/Code/User/globalStorage/rooveterinaryinc.roo-cline/` |
| Linux | `~/.config/Code/User/globalStorage/rooveterinaryinc.roo-cline/` |
| Windows | `%APPDATA%\Code\User\globalStorage\rooveterinaryinc.roo-cline\` |
| Remote / WSL / dev container | `~/.vscode-server/data/User/globalStorage/rooveterinaryinc.roo-cline/` on the remote side |
| Windows store seen from WSL | `/mnt/c/Users/<user>/AppData/Roaming/Code/User/globalStorage/rooveterinaryinc.roo-cline/` |

- **Other editors.** Replace `Code` with `Code - Insiders`, `VSCodium`, `Cursor`, `Windsurf` and so on.
  For the nightly build, replace the folder with `rooveterinaryinc.roo-code-nightly`. Glob over both.
- **Remote hosts.** `roo:src/package.json` sets no `extensionKind`, so VS Code's default (`workspace`)
  applies: in Remote-SSH, WSL or dev-container windows Roo runs on the remote host and writes to the
  `.vscode-server` path. A 3.9.x fix "task history to be lost when using WSL" (`roo:CHANGELOG.md`) confirms
  WSL is a real case.
- **Override.** The `roo-cline.customStoragePath` setting (`roo:src/package.json` line ~334;
  documented in `roo:apps/docs/docs/features/settings-management.md`, "Set Custom Storage Path"). It is a
  VS Code setting, **not an env var**. To honour it, aigrep should read it from the editor's user
  `settings.json` (`<user-data>/User/settings.json`). This is an inference: Roo reads it through
  `vscode.workspace.getConfiguration`, so a workspace-level value could also apply. With a custom path, the
  `tasks/` folder lives directly under that path.
- **Project-local store.** None. Roo writes `.roo/` rules and modes in the project, but no tasks.

### CLI

`~/.vscode-mock/global-storage/` (`roo:packages/vscode-shim/src/context/ExtensionContext.ts`:
`path.join(HOME || USERPROFILE, ".vscode-mock")` + `"global-storage"`; also
`DEFAULT_CLI_TASK_STORAGE_PATH` in `roo:apps/cli/src/lib/task-history/index.ts`). Tasks live in
`~/.vscode-mock/global-storage/tasks/<taskId>/`. On Windows this is `%USERPROFILE%\.vscode-mock\…`.
`--ephemeral` sessions go to a temp dir and are not kept (`roo:apps/cli/README.md`). There is no env-var
override for this path in the sources.

## Format and schema

All files are **pretty-printed or compact JSON, not JSONL**. They are written with `safeWriteJson`
(`roo:src/utils/safeWriteJson.ts`). File names come from `roo:src/shared/globalFileNames.ts`.

```
<root>/tasks/
  _index.json                    # cache: {version: 1, updatedAt, entries: HistoryItem[]}  (3.49.0+)
  <taskId>/
    history_item.json            # HistoryItem (3.49.0+)
    ui_messages.json             # ClineMessage[]: the transcript as the UI shows it
    api_conversation_history.json# ApiMessage[]: Anthropic MessageParam-shaped turns sent to the model
    task_metadata.json           # {files_in_context: FileMetadataEntry[]}
    checkpoints/                 # shadow git repo (only if checkpoints are on); ignore
    claude_messages.json         # very old name of api_conversation_history.json; Roo migrates it
<root>/settings/, <root>/cache/  # not sessions; ignore
```

**One session is one `tasks/<taskId>/` folder.** A subtask (`new_task`) is its own folder, linked through
`parentTaskId`, `rootTaskId` and `childIds` in its `HistoryItem`.

### Task id

- **3.53.0**: UUID v7 (`roo:src/core/task/Task.ts`: `import { v7 as uuidv7 } from "uuid"`,
  `this.taskId = historyItem ? historyItem.id : (taskId ?? uuidv7())`).
- **v3.8.0 and v3.11.0**: UUID v4 (`crypto.randomUUID()` in `src/core/Cline.ts` at those tags).
- **v3.0.0** (the Cline fork point): `Date.now().toString()`, a millisecond epoch string, the same as
  Cline.

The adapter must accept all three id shapes. The folder name is the id.

### `history_item.json` / `_index.json` (HistoryItem)

The schema is `historyItemSchema` (`roo:packages/types/src/history.ts`). It has:

- `id`, `number`, `ts`, `task` (the first prompt, used as the title)
- `tokensIn`, `tokensOut`, `cacheWrites`, `cacheReads`, `totalCost`, `size`
- `workspace` (the project path)
- `mode`, `apiConfigName`, `status` (`active` | `completed` | `delegated`)
- `rootTaskId`, `parentTaskId`, `childIds`, `delegatedToId`, `awaitingChildId`, `completedByChildId`,
  `completionResultSummary`

`ts` is the time of the **last** relevant message, not the start (`roo:src/core/task-persistence/taskMetadata.ts`).

`_index.json` has `version: 1` (`roo:src/core/task-persistence/TaskHistoryStore.ts`, `loadIndex` and
`flushIndex`). It is a debounced cache; Roo rebuilds it from the per-task files. **Prefer
`history_item.json` per folder** and use `_index.json` only as a fast path.

**Version history.**

- **Per-task files (3.49.0+).** Added in 3.49.0 (2026-02-19): "Add per-task file-based history store"
  (`roo:CHANGELOG.md`).
- **Before 3.49.0.** The HistoryItem list lived only in VS Code `globalState` under key `taskHistory`. On
  disk that is the editor's `User/globalStorage/state.vscdb` SQLite, table `ItemTable`, row keyed by the
  extension id, JSON value with a `taskHistory` array. That mapping is VS Code's, and Roo's sources are
  silent on it.
- **Migration.** On first start of 3.49.0+, Roo copies that list into per-task files and sets
  `taskHistoryMigratedToFiles` (`roo:src/core/webview/ClineProvider.ts`, `initializeTaskHistoryStore`). So
  a user who never ran 3.49.0+ has task folders with **no** `history_item.json`.
- **Adapter fallback.** When `history_item.json` is missing, either read `state.vscdb` read-only (same
  approach as the `cur` and `cpv` adapters), or derive everything from `ui_messages.json` and
  `api_conversation_history.json` (see below).
- **`workspace` field.** Added in 3.11.8 ("Add workspace tracking to history items", `roo:CHANGELOG.md`).
  Older items have no `workspace`.

### `ui_messages.json` (ClineMessage[])

The schema is `clineMessageSchema` (`roo:packages/types/src/message.ts`): `ts` (epoch ms), `type`
(`"ask"` | `"say"`), `ask?`, `say?`, `text?`, `images?`, `partial?`, `reasoning?`, `checkpoint?`,
`apiProtocol?`, …

The `ask` and `say` values are enums in the same file. The `tool` payload, `ClineSayTool`, is in
`roo:packages/types/src/vscode-extension-host.ts`. It is JSON inside `text`, with `tool`
(`editedExistingFile` | `appliedDiff` | `newFileCreated` | `readFile` | …), `path`, `diff`, `content`,
`batchDiffs[]` and `batchFiles[]`.

### `api_conversation_history.json` (ApiMessage[])

Anthropic `MessageParam` (`role`: `user` | `assistant`, `content` string or blocks such as `text`,
`tool_use`, `tool_result`, `image`, `thinking`), plus `ts?`, `isSummary?`, `condenseId?`,
`truncationParent?` and similar (`roo:src/core/task-persistence/apiMessages.ts`). Roo has used native
tool calling since ~3.3x (`roo:CHANGELOG.md`), so tool calls appear as `tool_use` blocks. Older tasks
have XML tool tags inside assistant text.

### `task_metadata.json`

The schema is `taskMetadataSchema` (`roo:src/core/context-tracking/FileContextTrackerTypes.ts`):
`{files_in_context: [{path, record_state: active|stale, record_source:
read_tool|user_edited|roo_edited|file_mentioned, roo_read_date, roo_edit_date, user_edit_date}]}`.
`path` is relative to the workspace.

## Fields aigrep needs

| aigrep field | where | notes |
|---|---|---|
| `Session.id` | folder name, or `HistoryItem.id` | three id shapes, see above |
| `project` | `HistoryItem.workspace` | Fallback: parse `# Current Workspace Directory (<path>) Files` in the `<environment_details>` of the first user turn in `api_conversation_history.json` (`roo:src/core/environment/getEnvironmentDetails.ts`). Orphan = that path is gone. On a remote or WSL host the path is the remote one. |
| `branch` | **none** | Roo records no git branch. The `checkpoints/` shadow repo is not the user's branch. Leave it `None`. |
| `model` | **not in HistoryItem** | Parse `<model>…</model>` from `# Current Mode` in `<environment_details>` inside user turns of `api_conversation_history.json` (`getEnvironmentDetails.ts` line ~227). Take the last one. `apiConfigName` is a profile name, not a model. |
| `started` | `ts` of `ui_messages[0]` | That entry is always the task `say:text` (comment in `taskMetadata.ts`). Fallback: UUID v7 timestamp, or a `Date.now()` id. |
| `duration` | last `ui_messages` `ts` minus first | `HistoryItem.ts` is the last message's time |
| `Message.ts` | `ClineMessage.ts` | epoch ms |

### Role mapping from `ui_messages.json`

This mapping is a proposal derived from the enums; the sources do not define it.

| aigrep role | Roo messages |
|---|---|
| user | First `say:"text"` (the task); `say:"user_feedback"`; text answers to `ask:"followup"` |
| agent | Later `say:"text"`; `say:"completion_result"`; `say:"reasoning"` (or skip it); `ask:"followup"` (agent question) |
| shell | `ask:"command"` (`text` = command line), followed by `say:"command_output"` lines, which go into `shell_output` |
| diff | `ask:"tool"` / `say:"tool"` whose JSON `tool` is `editedExistingFile`, `appliedDiff` or `newFileCreated`. Use `diff` / `batchDiffs[].diffs[].content` for `diff_lines`, and `path` for `files_touched`. `say:"user_feedback_diff"` too. |
| tool | Other `tool` JSON (`readFile`, `searchFiles`, `listFiles*`, `codebaseSearch`, …); `ask:"use_mcp_server"` and `say:"mcp_server_response"` |
| code | Fenced blocks inside agent text (split them out, as for the other adapters) |
| skip | `say:"api_req_started"` (JSON with tokens, cost, `apiProtocol`; no model), `api_req_*`, `checkpoint_saved`, `condense_context`, `resume_task`, `resume_completed_task`, `error`, and `partial:true` entries |

- **Files touched.** Combine the `path` values from diff and tool messages with
  `task_metadata.json.files_in_context[].path` where `record_source` is `roo_edited` or `user_edited`.
- **Prefer `ui_messages.json`.** It carries command output and diffs ready to display. Use
  `api_conversation_history.json` only for the model and project fallbacks. After context condensing it
  is rewritten, so it is not a full transcript.

## Resume

**VS Code extension: there is no resume command.** A task can only be reopened from the History view
inside the extension. The extension registers commands (`roo:src/package.json`, `contributes.commands`)
but none takes a task id. Its URI handler (`roo:src/activate/handleUri.ts`) handles only OAuth callbacks
(`/openrouter`, `/requesty`, …), so no `vscode://` link opens a task either. **This confirms `plan.md`**:
`none`, with a reason like "reopen from the Roo task history panel".

**CLI sessions can be resumed.** `roo:apps/cli/src/index.ts` has `--session-id <session-id>` ("Resume a
specific task by session ID") and `-c, --continue` ("Resume the most recent task in the current
workspace"). `roo:apps/cli/src/commands/cli/run.ts` sets these rules:

- The id must match a UUID pattern (`roo:apps/cli/src/lib/utils/session-id.ts`).
- The id must belong to the **current workspace**: `resolveWorkspaceResumeSessionId` throws "Session not
  found in current workspace". `-w/--workspace` defaults to the cwd.
- A prompt is not allowed together with `--session-id`.
- The CLI reads only its own `~/.vscode-mock/global-storage` store, never the editor's.

So, for sessions found under `~/.vscode-mock/global-storage/tasks/`:

```
cd <project> && roo --session-id {id}
```

Sessions in the editor store get no resume command, even though their ids are UUIDs.

## Read-only safety

- **No database and no long-held lock.** Writers take a short advisory lock with `proper-lockfile`
  (which creates a `<file>.lock` **directory** next to the target). They write
  `.<name>.new_<ts>_<rand>.tmp`, rename the old file to `.<name>.bak_<ts>_<rand>.tmp`, then rename the
  new file into place (`roo:src/utils/safeWriteJson.ts`).
- **What a reader should do.** Read with plain `open(O_RDONLY)` and never take the lock. If the target
  is missing or fails to parse during the swap window, retry briefly, then skip it and pick it up on the
  next watcher event. Ignore `.*.tmp` files, `*.lock` dirs, `_index.json` (cache only) and
  `checkpoints/`.
- **Do not create anything under `tasks/`.** `TaskHistoryStore` runs `fs.watch` on the tasks dir and
  reconciles every 5 minutes (`TaskHistoryStore.ts`, `startWatcher` /
  `startPeriodicReconciliation`). aigrep's own notify watcher is read-only, so this is fine.
- **Legacy `state.vscdb` fallback.** Open it with `?mode=ro&immutable=1` or a temp copy, as `plan.md`
  already says for SQLite stores.

## Differences from Cline (for a shared parser)

Roo forked Cline at Roo v3.0.0. The task-folder core is still shared: `tasks/<id>/ui_messages.json`,
`api_conversation_history.json` and `task_metadata.json`, with the same ClineMessage `ask`/`say` model
and the same Anthropic-shaped API history. A shared `cline_family` parser for those three files is
viable, with these per-harness differences:

| aspect | Roo 3.53.0 | Cline (`cline:apps/vscode/src`) |
|---|---|---|
| extension id / store folder | `rooveterinaryinc.roo-cline` (+ `roo-code-nightly`) | `saoudrizwan.claude-dev` |
| task id | UUID v7 now; UUID v4 earlier; `Date.now()` at the fork | `Date.now()` string (as at the fork point; confirm in the Cline ticket) |
| HistoryItem list | per-task `history_item.json` + `tasks/_index.json` (3.49.0+); before that `globalState.taskHistory` | `state/taskHistory.json` under the data dir (`cline:…/sdk/legacy-state-reader.ts`), migrated from `globalState` (`cline:…/extension.ts`) |
| HistoryItem project field | `workspace` | `cwdOnTaskInitialization` (`cline:…/shared/HistoryItem.ts`) |
| subtasks | `parentTaskId` / `rootTaskId` / `childIds` / `status` | not in this form |
| `task_metadata.json` | `files_in_context` only; dates named `roo_read_date` / `roo_edit_date`; source `roo_edited` | also `model_usage[]` (model id, provider, mode) and `environment_history[]`; `cline_read_date` / `cline_edit_date`; source `cline_edited` (`cline:…/core/context/context-tracking/ContextTrackerTypes.ts`) |
| model | only `<model>` in environment_details | `task_metadata.model_usage[]` (better) |
| extra per-task files | none | `context_history.json`, `settings.json` |
| ask/say enums | adds `condense_context`, `subtask_result`, `codebase_search_result`, `user_edit_todos`, `reasoning`, … | its own additions; treat unknown values as `tool` / skip |
| `ClineSayTool.tool` | adds `appliedDiff`, `batchDiffs`, `batchFiles`, `codebaseSearch`, `updateTodoList`, `skill`, … | differs; parse defensively |
| custom store path | `roo-cline.customStoragePath` setting | not checked here |
| CLI | `roo`, store `~/.vscode-mock/global-storage`, `--session-id` resume | Cline's CLI: see the Cline ticket |

**Kilo Code (`kil`)** is a fork of Roo, so it probably sits closer to Roo than to Cline. That is
unverified here and is left to its own ticket.

## Support level

**Recommend `partial`. This confirms `plan.md`.**

- **What works.** The transcript is complete and easy to parse: plain JSON, a stable schema since the
  Cline days, and every aigrep role is recoverable.
- **Why not `full`.**
  - The editor store has no resume command, and that is where almost all sessions are.
  - There is no git branch.
  - The model only shows up through environment_details text.
  - Store discovery depends on the editor variant and a VS Code setting.
  - Pre-3.49 history needs the `state.vscdb` fallback.
  - Upstream is archived.
- **CLI sessions** could be marked resumable one by one, since the adapter knows the store each session
  came from. That does not change the harness-level support.

## Fixture plan

No local store was available. Build the fixture **by hand from the schemas above** (or, better, record one
from a throwaway VS Code profile with Roo 3.53.0 on a scratch repo and then scrub it). Use tiny files with
no secrets, under `fixtures/roo/`:

```
globalStorage/rooveterinaryinc.roo-cline/tasks/
  _index.json                                   # version 1, two entries
  0193b0a4-…-uuidv7/                            # modern task: every role
    history_item.json                           # workspace=/tmp/aig-fixture/proj (missing on disk -> orphan)
    ui_messages.json                            # say:text (task), say:text agent with a ```rust fence,
                                                # ask:tool readFile, ask:tool appliedDiff (diff + path),
                                                # ask:command "cargo test" + say:command_output x2,
                                                # say:user_feedback, say:completion_result,
                                                # say:api_req_started + checkpoint_saved (must be skipped), one partial:true
    api_conversation_history.json               # 1 user turn with <environment_details> holding <model> and
                                                # "# Current Workspace Directory (...) Files"; tool_use/tool_result
    task_metadata.json                          # files_in_context: one roo_edited, one read_tool
  1712345678901/                                # legacy Date.now() id, no history_item.json (pre-3.49):
    ui_messages.json, api_conversation_history.json   # project and model come only from environment_details
  child-uuid/                                   # subtask with parentTaskId -> first task
  .history_item.json.new_1_x.tmp                # must be ignored
vscode-mock/global-storage/tasks/<uuid>/        # one CLI task, to test the per-source resume command
```

Add a malformed `ui_messages.json` (truncated JSON) to test the defensive-parse warning path.

## Where sources are silent

- The exact default globalStorage paths per OS, and the `state.vscdb` key casing, are VS Code behaviour,
  not stated in Roo's sources.
- Whether a workspace-level `roo-cline.customStoragePath` is honoured, as opposed to the user-level one
  (the code calls `getConfiguration`, so probably yes).
- The exact release where task ids moved from `Date.now()` to UUID v4 (somewhere in 3.0.0 to 3.8.0) and
  then to UUID v7.
- The successor (community) repo after the archive, and whether it keeps the id and layout.
- Any guarantee of read-safety beyond the atomic rename in `safeWriteJson`.
