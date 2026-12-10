# Harness store: Amp (`amp`)

Research for `.scratch/aigrep/issues/23-harness-store-amp.md`.

**Method.** Amp is closed source, so the primary sources are Amp's own shipped code and its official docs:

- **Current CLI:** `@ampcode/cli` / `@ampcode/cli-linux-arm64` **0.0.1796918443-g16645f**, built
  2026-12-10. This is a Bun-compiled native binary with the JS bundle embedded, mostly as UTF-16
  source text. I unpacked it with `npm pack` and searched it statically. I did **not** run it.
- **Older CLIs:** `@sourcegraph/amp` releases that still shipped a plain `dist/main.js`. I read
  0.0.1756684895 (2025-09), 0.0.1772323326 (2026-03-01), 0.0.1775019248 (2026-04-01) and
  0.0.1777594497 (2026-05-01). I also grepped the native builds 0.0.1780273161 (2026-06) and
  0.0.1788235252 (2026-09) for markers.
- **Official docs:** <https://ampcode.com/docs/threads>, `/docs/cli`, `/docs/cli/execute-mode`,
  `/security`, `/docs/enterprise/minimal-data-retention`, and the news RSS (`/news.rss`).
- **Secondary source:** `block/thread-manager-for-amp` (last push 2026-04-10), a third-party dashboard
  that parses Amp's local thread files. I use it only for message-content shapes the bundles don't
  spell out.
- **aikill's note** ([agent-path-amp.md][aikill]), re-checked against the above. Two of its claims
  are wrong; see "Differences".

**No Amp store exists on this machine**: there is no `~/.local/share/amp`, `~/.config/amp`,
`~/.cache/amp` or `~/.amp`, and no `amp` binary. So nothing below was seen on a real disk.

Short names used below: **CUR** = the current native bundle (Dec 2026). **M26** = `dist/main.js` of
the 2026-03-01 release. **S25** = the 2025-09 release.

## Headline

**Amp no longer keeps thread transcripts on local disk.**

- **Up to at least the 2026-03-01 build**, the CLI wrote one JSON file per thread to
  `<data>/amp/threads/T-<uuid>.json`. The code logs this as "Using centralized thread storage (CLI)"
  (S25), and M26 still builds the path as `join(dataDir, isDev ? "threads-development" : "threads")`.
- **From the 2026-04-01 build on**, threads are "thread actors" stored on Amp's servers. Every later
  build checked (Apr, May, Jun, Sep and Dec 2026) has no `threads`/`threads-development` storage
  path, and has `usesThreadActors` / `usesDtw` instead. In CUR, `amp threads export|markdown` read
  through `threadRemote.getThread()` (a server call), not from a file.
- **The docs agree:** "Thread data … user messages, LLM responses, … tool call results … stored" on
  GCP, and "Amp is the same agent and the same threads everywhere" (/security, /docs/threads).

What is left locally in CUR:

- prompt history (`history.jsonl`: typed prompts plus cwd, with no thread id);
- a hashed "last thread per checkout" pointer (`last-threads/`);
- per-thread debug **logs** under the cache dir (pruned after 7 days).

None of these is a transcript.

So aigrep can index Amp only from **legacy leftovers**: `threads/T-*.json` files written by builds
before about April 2026. The CLI never deletes them (CUR has no code that touches that directory).

## 1. Store location

### Data dir (`<data>`)

The resolvers in CUR are:

```js
La = join(homedir(), ".local/share"); Xl = process.env.XDG_DATA_HOME || La;
Yl = (platform === "win32" || platform === "darwin") ? La : Xl;  xg = join(Yl, "amp")      // one resolver
nl = join(process.env.XDG_DATA_HOME || join(homedir(), ".local/share"), "amp")              // main one
```

The legacy thread-storage resolver (S25 `UaA()`, M26 `$m6()`) is
`resolve(process.env.XDG_DATA_HOME || join(homedir(), ".local", "share"), "amp")` on **every** OS.

| OS | Legacy thread store (aigrep's target) | Notes |
|---|---|---|
| Linux | `${XDG_DATA_HOME:-~/.local/share}/amp/threads/T-*.json` | dev builds used `threads-development/` |
| macOS | `~/.local/share/amp/threads/T-*.json`. Honours `XDG_DATA_HOME` if set (legacy resolver). | **not** `~/Library/Application Support` |
| Windows | `%USERPROFILE%\.local\share\amp\threads\T-*.json` | `/security` gives `%USERPROFILE%\.local\share\amp\secrets.json`; the threads path is inferred from the same resolver |
| WSL | Linux path inside the distro. Windows-side: `/mnt/c/Users/<u>/.local/share/amp/threads` | `/docs/cli`: "The CLI supports macOS, Linux, and Windows through WSL". A Windows-side store exists only if a native win32 build ran (`@ampcode/cli-win32-x64` exists). The sources say nothing on how common that is. |

- **VS Code extension (legacy):** before the "centralized" store, the extension kept threads in
  `<vscode globalStorage>/…/threads3` (`threads3-development` for dev builds). S25 migrates them into
  `<data>/amp/threads`, guarded by a `<data>/migration/<done>` marker. Treat `threads3` as out of
  scope.
- **Env overrides:** only `XDG_DATA_HOME`. In CUR, **`AMP_HOME` is the install root**
  (`exec "${AMP_HOME:-$HOME/.amp}/bin/amp"`; "Install required tools like ripgrep to `$AMP_HOME/bin`").
  It is not a data-dir override.
- **Project-local stores:** none. `<repo>/.amp/` holds settings, plugins and tools only (docs).

### Other files in `<data>` and the cache dir (CUR, for context; not session stores)

- **`<data>`:**
  - `secrets.json` (credentials; **never read**)
  - `history.jsonl`
  - `session.json` (UI state: `lastThreadId`, `lastExecuteThreadId`, `agentMode`, …)
  - `last-threads/<sha256(workspaceRoot)[:16]>[-<sha256(terminal)[:16]>]-<mode>-<env>`: a JSON
    string holding a thread id
  - `oauth/locks/`, `ide/`, `daemon/`, `runner/`, `net/`
- **Cache dir:** `${XDG_CACHE_HOME:-~/.cache}/amp`. One CUR resolver uses `%LOCALAPPDATA%\amp` on
  Windows. It holds:
  - `logs/cli.log`
  - `logs/threads/<T-id>.log`: logtape debug records, deleted when older than 604800000 ms (7 days)
  - `pids/`, `bin/`, `global-plugins/`, `global-skills/`, `repositories/`, `workspace-restore*/`

## 2. Format and schema (legacy `T-*.json`)

There is one pretty-printed JSON object per file. The filename is the thread id, which matches
`/^T-[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/` (the zod schema in CUR and M26).

M26 creates a thread as:

```js
{ id, v: 0, created: Date.now(), messages: [], agentMode, env: { initial: await getThreadEnvironment() } }
```

| Key | Meaning | Source |
|---|---|---|
| `v` | **revision counter**, bumped on every edit. The thread service picks the newest copy by `v`. This is **not** a schema version. | M26 `og6()`, `Su(X)` comparisons |
| `id` | `T-<uuid>` | M26 |
| `created` | epoch ms | M26, thread-manager |
| `title` | optional, set by the agent or `amp threads rename` | thread-manager |
| `agentMode` | e.g. `smart`, `rush` | M26 |
| `messages[]` | see below | M26, thread-manager |
| `env.initial.trees[]` | `{displayName, uri: "file:///abs/path", repository: {url}}`. The local file keeps `uri`; the copy uploaded to the server has `uri` stripped. | M26 sync code, thread-manager |
| `env.initial.tags[]` | optional | thread-manager |
| `relationships[]` | `{type: "handoff", role: "parent"\|"child", threadID}` | thread-manager |
| `visibility` / `meta` | sharing info | thread-manager |

**Messages** have this shape: `{role: "user"|"assistant", content: string | Block[], meta?: {sentAt: ms}, usage?: {...}}`.
`sentAt` appears in CUR and M26.

| Block | Shape |
|---|---|
| `text` | `{type:"text", text}` |
| `thinking` | `{type:"thinking", thinking}` |
| `image` | `{type:"image", source:{data, mediaType}}`. Skip it (base64). |
| `tool_use` | `{type:"tool_use", id, name, input}`. Tool names in M26: `Bash` (`input.cmd`, `input.cwd`), `edit_file` (`path, old_str, new_str`), `create_file` (`path, content`), `apply_patch`, `undo_edit`, `Read`, `Grep`, `glob`, `handoff`, `Task`. |
| `tool_result` | `{type:"tool_result", toolUseID, run:{status:"done", result}}`. For `Bash`, `result` is `{output, exitCode}` (M26 Bash tool; thread-manager). Older files may use `content`/`tool_use_id` instead. |

- **Schema version markers:** none found. The sources say nothing on how the format changed over
  time. Parse defensively: unknown block types become `Tool`, and an unknown top-level shape gives an
  adapter warning.
- **`history.jsonl`** has lines of `{"text": "...", "cwd": "/abs"}` (older lines may be bare
  strings). It has no thread id and no timestamp, it is byte-capped, and it is written through a
  `.lock` file. **It cannot be tied to a session, so don't index it.**

## 3. Fields aigrep needs (from a legacy `T-*.json`)

| `Session` field | Source | Notes |
|---|---|---|
| `id` | `id`, or the filename stem | `T-…` |
| `project` | `fileURLToPath(env.initial.trees[0].uri)` | multi-root: take `trees[0]`. A missing `uri` gives an unknown project. |
| `project_exists` | `Path::exists(project)` | orphan = `!exists` |
| `branch` | **none** | The sources don't show a branch field in `env.initial` (only the repo URL). |
| `model` | **unreliable** | thread-manager sets `model: undefined` for local files. `usage` may carry a model; not verified. Leave `None`. |
| `started` | `created` (ms) | |
| `duration` | last `messages[].meta.sentAt` minus `created`. Fall back to file mtime minus `created`. | `sentAt` is optional |
| `source_path` | the file | |

| `Message.role` | Derived from |
|---|---|
| `User` | `role:"user"` text blocks (a user message can also carry `tool_result` blocks; split them out) |
| `Agent` | `role:"assistant"` `text` (and optionally `thinking`) |
| `Shell` | `tool_use name:"Bash"`: `input.cmd`, with the paired `tool_result.run.result.output`/`exitCode` as `shell_output` |
| `Diff` | `edit_file` (`old_str`→`new_str`), `create_file` (`content`), `apply_patch` (patch text). `files_touched` comes from `input.path`. |
| `Code` | fenced blocks in `Agent` text |
| `Tool` | every other `tool_use`/`tool_result` |

## 4. Resume

**`amp threads continue {id}`.** This is confirmed, and the mock's string is right.

- **CUR command definition:** `continue [threads...]`, "Continue an existing thread by resuming the
  conversation. Each thread can be a thread URL or ID." The flags are `--last` and `--pick`
  (deprecated).
- **Docs:** /docs/threads ("Run `amp threads continue T-…` to attach the CLI to a thread"), and the
  news posts "amp dash x" (2025-07-24) and "Streaming JSON" (2025-09-09).
- **Where to run it:** from the project dir. The thread itself is on the server; for runner threads
  "the thread keeps its existing directory".
- **Caveats:**
  - It needs network and `amp login`.
  - An archived thread fails ("This thread is archived and cannot be continued") until it is
    unarchived with `amp threads archive <id> --unarchive`.
  - A legacy local-only thread that never synced may not exist on the server. The sources say
    nothing on whether `continue` still uploads such files.

## 5. Read-only safety

- **No database and no locks.** There is no SQLite, WAL or LevelDB for threads. The legacy writer
  flushed dirty threads on a debounce. I did not confirm an atomic rename for thread files, so a read
  may hit a half-written file: retry once, then skip with a warning.
- Open the files read-only and never write. Skip `.lock`/`.amptmp` files.
- **Never open `secrets.json`.** It holds plaintext API tokens.
- Since CUR never touches `threads/`, the legacy files are effectively frozen.

## 6. Support level

`plan.md` says **experimental**. The evidence supports keeping **experimental**, but its scope
should be stated:

- Index the legacy `threads/T-*.json` only.
- In Sources, show: "Amp ≥ Apr 2026 stores threads on ampcode.com; only older local threads are
  indexed."
- With no store present, show "none found" instead of an error.
- An opt-in importer that shells out to `amp threads list --json` / `amp threads export <id>` would
  give full coverage. It breaks the local-only premise (it needs network and auth), so leave it out
  of the MVP.

## 7. Fixture plan

The sources don't provide a real sample, and Amp isn't installed here. Hand-write synthetic files
that match §2, under `tests/fixtures/amp/.local/share/amp/threads/`:

1. `T-00000000-0000-4000-8000-000000000001.json`:
   - a user prompt;
   - an assistant reply with a fenced `rust` block (Code);
   - `Bash` `{cmd:"cargo test"}` with its `tool_result` `{output, exitCode:0}` (Shell);
   - `edit_file` with `old_str`/`new_str` (Diff);
   - `Read` (Tool);
   - `meta.sentAt` on every message;
   - `trees[0].uri` = `file:///tmp/aigrep-fixture-proj`, with `repository.url`.
2. `…0002.json`: `create_file` and `apply_patch`; `trees[0].uri` pointing at a path that doesn't
   exist (**orphan**); a `handoff` relationship to `…0001`.
3. `…0003.json`: a string `content`, an old-style `tool_result.content`/`tool_use_id`, an unknown
   block type, and no `meta`. This tests defensive parsing.
4. `history.jsonl` and `secrets.json` (dummy value) as decoys. Assert that both are ignored.

**To get a real sample:**

- Copy `~/.local/share/amp/threads/*.json` from any machine that ran Amp before April 2026, then
  scrub text, paths and URLs.
- Or, in a throwaway `HOME`, install `@sourcegraph/amp@0.0.1772323326-g24a24e` (the last JS build
  with local storage), log in and run a short thread. This needs an account and credits.

## Differences from `plan.md` / the mock (`Main.dc.html`)

- **Store, mock `~/.local/share/amp/threads`:** correct only for **legacy** builds (before about
  April 2026). Current Amp writes no transcripts locally. Also add `$XDG_DATA_HOME/amp/threads` and
  `%USERPROFILE%\.local\share\amp\threads`.
- **Resume, mock `amp threads continue {id}`:** **confirmed**. Fill in `plan.md`'s "verify" with it,
  and note that it needs network and login.
- **Mock warning "amp thread schema v3 not recognised":** misleading. `v` is a per-thread revision
  counter, not a schema version, so don't use `v` to detect the schema.
- **Mock "49 sessions, last 3d":** implies a live, growing store. On current Amp the count is frozen,
  and is often 0.
- **aikill note:** `AMP_HOME` is **not** a data-dir override (it is the install root). Its "default
  data root is identical on every OS" holds, but it misses `XDG_DATA_HOME`. It also says the local
  dir is a cache synced to the server; that was true only for pre-April-2026 builds.

## Sources

- Current CLI binary: `npm pack @ampcode/cli-linux-arm64@0.0.1796918443-g16645f` (static string
  search; the build date 2026-12-10 is embedded). The package was renamed from `@sourcegraph/amp`:
  <https://ampcode.com/news/npm-package-changes> (its `package.json` description).
- Legacy bundles: `@sourcegraph/amp@0.0.1756684895-g3efcfc`, `@0.0.1772323326-g24a24e`,
  `@0.0.1775019248-g482f31`, `@0.0.1777594497-gcbffc5` (`dist/main.js`); native
  `@ampcode/cli-linux-arm64@0.0.1780273161-g9c84ba`, `@0.0.1788235252-g761412`.
- <https://ampcode.com/docs/threads>: threads live on ampcode.com, `amp threads continue`,
  `markdown`, `export`, `list`, `search`.
- <https://ampcode.com/docs/cli>: platforms (Windows through WSL).
- <https://ampcode.com/security>: thread data is stored on GCP; the `secrets.json` paths for
  Linux, macOS and Windows.
- <https://ampcode.com/news/amp-x>, <https://ampcode.com/news/streaming-json>: `threads continue`
  with `-x`.
- `block/thread-manager-for-amp` `server/lib/threadTypes.ts`, `threadProvider.ts`,
  `threadParsing.ts`, `constants.ts` (main, 2026-04-10): local file shape and content blocks.
- [aikill]: https://github.com/tinesoft/aikill/blob/develop/.scratch/aikill/research/agent-path-amp.md
