# Research: Windsurf (`wsf`) harness store

Ticket: `.scratch/aigrep/issues/16-harness-store-windsurf.md`. Researched 2026-12-10.

## TL;DR

- **Windsurf is now Devin Desktop**, and Cascade, the agent whose sessions `plan.md` assumes, has been
  **removed**. Devin Desktop v3.0.12 (2026-06-02): "Windsurf is now Devin Desktop." v3.9.19
  (2026-09-08): "Cascade has been removed. Devin Local is now the only agent available in Devin
  Desktop", with a "Continue in Devin Local" prompt to migrate old conversations [S1]. The docs
  say Devin Desktop "no longer starts new Cascade conversations and no longer opens old ones" [S2].
- That leaves the `wsf` harness with **two stores**:
  1. **Legacy Cascade** (frozen, read-only history): `~/.codeium/windsurf/cascade/<cascade-id>.pb`.
     Each file is AES-256-GCM-encrypted protobuf, sealed with a key the community reports as a
     global constant in the language-server binary. The files *can* be decoded, but only with
     reverse-engineered knowledge that no first-party source publishes [S5][S6][S7].
  2. **Devin Local** (all new sessions): the **Devin CLI** SQLite store `sessions.db`. Devin
     Local is "our next-generation agent harness shared with Devin CLI" [S3]. These sessions
     **can be resumed** with `devin -r <id>` [S4].
- Recommendation: keep `wsf` at **experimental** (legacy Cascade `.pb`), not partial. Model Devin
  Local / Devin CLI as its own harness at **full** support, since it has a real resume command.
  That needs a new adapter and harness code, beyond the 22 in `plan.md`; see *Differences from
  plan.md*.

## Sources

Primary (first-party) sources:

- [S1] Devin Desktop changelog: https://docs.devin.ai/desktop/changelog (v3.0.12, v3.9.19,
  v3.10.23, v3.12.32, v3.15.14, v3.16.11)
- [S2] Cascade (legacy) docs: https://docs.devin.ai/desktop/cascade/cascade
- [S3] Devin Local overview: https://docs.devin.ai/desktop/devin-local/overview.md
- [S4] Devin CLI essential commands: https://docs.devin.ai/cli/essential-commands
- [S8] Devin CLI changelog: https://docs.devin.ai/cli/changelog
- [S9] Air-gapped on-disk formats: https://docs.devin.ai/federal/air-gapped/on-disk-formats.md
- [S10] Devin CLI config file: https://docs.devin.ai/cli/reference/configuration/config-file.md

Secondary sources (community reverse engineering; each one is marked wherever it is used):

- [S5] deja-vu issue #308, the Windsurf Cascade spec: https://github.com/vshulcz/deja-vu/issues/308
- [S6] deja-vu PR #5007, the parser built from that spec (merged 2026-10-14):
  https://github.com/vshulcz/deja-vu/pull/5007
- [S7] DCR, devin-conversations-retriever: https://github.com/yoikitsune/OUTILS_15_devin-conversations-retriever
  (its decryption code credits `dayearleo/windsurf-local-user-data-decryption`, MIT)
- [S11] Exafunction/codeium issue #127, "Chat history Export and Search" (user reports only, with
  no staff reply): https://github.com/Exafunction/codeium/issues/127
- [S12] aikill path research:
  https://github.com/tinesoft/aikill/blob/develop/.scratch/aikill/research/agent-path-windsurf.md
  (from direct inspection of a macOS install, Aug 2026)
- [S13] devinmonitor (Go): https://pkg.go.dev/github.com/garywhat/devinmonitor

**Local inspection:** there is no Windsurf, Devin Desktop or Devin CLI install on this research
machine (Linux devcontainer). `~/.codeium`, `~/.windsurf` and `~/.config/Windsurf` are all absent,
so nothing below was checked against real local bytes.

## 1. Store locations

### Legacy Cascade (`.pb`)

| OS | Path | Confidence |
|---|---|---|
| macOS | `~/.codeium/windsurf/cascade/<cascade-id>.pb` | verified on disk by [S12]; also [S5] (Devin Desktop 3.5.17) |
| Linux | `~/.codeium/windsurf/cascade/` | [S5][S7] say the root is the same on all OSes. `~/.codeium` ignores `XDG_*` (windsurf.vim#290, cited in [S12]) |
| Windows | `%USERPROFILE%\.codeium\windsurf\cascade\` | [S7]. The official MCP doc gives `%USERPROFILE%\.codeium\windsurf\` as the Windows root (cited in [S12]) |
| WSL | Windows-side store: `/mnt/c/Users/<user>/.codeium/windsurf/cascade/` | inferred from the Windows path. No source covers WSL |

- **Siblings, not sessions:** `implicit/<uuid>.pb` and `brain/`. Both [S5] and [S6] exclude them.
  [S11] users report that `implicit/` is also encrypted. Its purpose is undocumented.
- **Env override:** none. [S5]: "no native relocation variable exists."
- **Project-local store:** none. `.windsurf/` and `.devin/` hold only rules and workflows [S2][S12].
- **Air-gapped Desktop:** the language-server state lives in `~/.codeium/windsurf-airgap/` [S9].
  It probably has the same layout; unverified.
- **`state.vscdb` holds no transcripts.** [S5]: "A fresh 3.5.17 install had no Cascade
  transcripts there." `User/workspaceStorage/<hash>/state.vscdb` holds only chat-panel UI state
  [S12]. Unlike Cursor, aigrep should not read `state.vscdb` for `wsf`.

### Devin Local / Devin CLI (`sessions.db`)

| OS | Path | Confidence |
|---|---|---|
| Linux | `~/.local/share/devin/cli/sessions.db` | [S7][S13]. Official docs give only the federal sibling `~/.local/share/devin/cli-federal/sessions.db` and say the standard build uses `cli` [S9] |
| macOS | **conflicting sources**: `~/.local/share/devin/cli/sessions.db` per [S7], and the official federal page lists "Linux and macOS" as `~/.local/share/...` [S9]; but `~/Library/Application Support/devin/cli/sessions.db` per [S13] | the adapter should probe both |
| Windows | `%APPDATA%\devin\cli\sessions.db` | [S13]; the federal equivalent `%APPDATA%\devin\cli-federal\sessions.db` is official [S9] |
| WSL | `/mnt/c/Users/<user>/AppData/Roaming/devin/cli/sessions.db` | inferred |

- **Env overrides (official):** `DEVIN_SESSIONS_DIR` "moves the session history database to another
  directory" (CLI v3000.11.92, 2026-10-14). `DEVIN_SESSION_STORE=files` "keep[s] session history as
  a folder of files" (v3000.11.205) [S8]. `XDG_DATA_HOME` is honoured on macOS and Linux, not on
  Windows [S9]. [S13] also names `DEVIN_DATA_DIR`; no official source confirms it.
- **SDK sessions** live in a separate store under `~/.devin-sdk` (`stateDir`), "isolated from any
  Devin CLI you use interactively" (https://docs.devin.ai/sdk/guides/local-sessions.md). Out of scope.
- **Is the Desktop store the same file as the CLI store?** The docs strongly imply it: "harness
  shared with Devin CLI" [S3], and "Reopening a session (`devin -r`, or a click in the Devin Desktop
  sidebar)" [S8]. No page states it outright.

## 2. Format and schema

### Legacy Cascade `.pb` (all details from secondary sources [S5][S6][S7])

- **One file per conversation.** The filename is the `cascade_id` (a UUID). It contains no
  timestamp, so use mtime as the last-activity fallback [S12].
- **Envelope:** a 12-byte nonce, then the ciphertext, then a 16-byte GCM tag. AES-256-GCM, no AAD.
  [S5] gives the key as a 32-byte UTF-8 constant "verified against the bundled
  `language_server_macos_arm` binary". [S7] also calls it "a known global constant". [S11] users
  instead claimed per-conversation keys; the working decoders in [S6][S7] contradict that. **No
  first-party source documents the key or the envelope.** The rule to follow: authenticate first,
  and skip and count any file whose tag fails; never parse unauthenticated bytes [S5][S6].
- **Plaintext:** protobuf `CortexTrajectory`. [S5] takes the field numbers from the generated
  descriptors in the bundled `extensions/windsurf`, not from guessing wire tags:
  - `CortexTrajectory`: 1 `trajectory_id`, 2 `steps` (repeated), 4 `trajectory_type`,
    6 `cascade_id` (= filename), 7 `metadata`, 8 `source`, 10 `renamed_title`
  - `CortexTrajectoryMetadata`: 1 `workspaces` (repeated), 2 `created_at`
  - `CortexWorkspaceMetadata`: 1 `workspace_folder_absolute_uri`, 2 `git_root_absolute_uri`,
    4 `branch_name`
  - `CortexTrajectoryStep`: 5 `metadata` (`CortexStepMetadata`: 1 `created_at`, 8 `completed_at`),
    19 `user_input` (1 `query`, 2 `user_response`), 20 `planner_response` (1 `response`,
    3 `thinking`, 8 `modified_response`)
  - Model: step-metadata field 28, per [S7]. [S5] does not map it.
- **Schema version marker:** none known. Versioning is implicit in the app build. [S5] warns that
  the descriptors are "brittle across releases". Now that Cascade is removed [S1], the format is
  frozen: no new `.pb` files are written, which makes the brittleness less of a concern.

### Devin CLI `sessions.db`

- SQLite. Officially: "Session history (SQLite). Contains conversation content" [S9].
- **Schema: no source documents it.** [S13]: "Devin CLI's SQLite schema is an internal
  implementation detail that may change between versions". It hints at a `sessions` table with a
  JSON `metadata` column. The CLI changelog shows the schema migrating ("repairs partial database
  migrations", "database that was written by a newer CLI") [S8]. The adapter needs a
  schema-version probe (e.g. `PRAGMA user_version` or a migrations table) behind an adapter
  warning.
- Session ids are "memorable word-pair IDs", e.g. `brisk-otter` (since v2026.4.24) [S8][S4].
  Older ids, and sessions migrated from Windsurf, may use other formats; unverified.
- Official alternative: `devin --export` writes a session as ATIF [S8]. That is a write-free
  read path, but running the harness binary from an indexer is not desirable.

## 3. Fields aigrep needs

| `Session` / `Message` field | Legacy Cascade `.pb` | Devin CLI `sessions.db` |
|---|---|---|
| session id | `cascade_id` (field 6), equal to the filename stem | word-pair id [S4] |
| project path | `git_root_absolute_uri`, else `workspace_folder_absolute_uri` (`file://` URI) [S5] | per-session project dir (the `/resume` picker shows "project directory" [S4][S8]); column unknown |
| orphan | decoded project path missing on disk. `vscode-remote://` URIs point inside a container and cannot be checked (treat as exists=unknown) [S12] | same rule |
| git branch | `branch_name` (7 → 1 → 4) [S5][S7] | unknown |
| model | step metadata field 28 [S7] (unconfirmed by [S5]) | unknown; `--model` is stored per resume [S8] |
| started / duration | `metadata.created_at`; last step `completed_at` minus first step `created_at` | unknown columns |
| role user | step `user_input` | unknown |
| role agent | step `planner_response.response`, falling back to `modified_response` (order unverified) [S5]. Skip `thinking` | unknown |
| tool / shell / diff / code, files touched | **not mapped by any source**. [S5] explicitly leaves them out of v1. [S7] gets "edited files" from checkpoints. Other step oneof variants (run-command, code-action, …) exist in the descriptors but are undocumented | unknown; ATIF export carries "per-step transcript details" [S8] |

## 4. Resume

- **Legacy Cascade: no resume, with a stronger reason than plan.md gives.** Devin Desktop "no
  longer opens old [Cascade conversations]" [S2]. Sessions can only be migrated in the UI with
  "Continue in Devin Local" [S1]. There is no CLI flag; [S5] calls private RPCs and
  `windsurf://`/`devin://` handlers "not a stable route". [S6] mentions `devin-desktop --sessions`
  as a manual fallback that "cannot target a specific ID". **No first-party source documents that
  flag**, so do not ship it.
- **Devin Local / CLI:** `devin -r {id}` (also `devin --resume {id}`), run from the project dir
  [S4]. Since v2026.4.30, "Resuming a session from a different directory now prompts you to
  choose", and "Resuming a Windsurf session with `devin -r` now shows the conversation history"
  [S8]. So migrated Windsurf conversations are resumable as Devin sessions.

## 5. Read-only safety

- **Cascade `.pb`:** each file is written whole by the language server. No sidecar locks are
  documented. Since Cascade's removal they should no longer change at all. Open read-only, read
  the bytes, decrypt in memory. Risk: low.
- **`sessions.db`:** SQLite, written by a background daemon (CLI v3000.13.4: "Local sessions now
  run in a background process") [S8]. The changelog mentions session locks ("Session-lock errors
  identify the process holding the lock") [S8]; whether these are SQLite locks or app-level locks
  is unstated. Open with `SQLITE_OPEN_READONLY` and `PRAGMA query_only=1`, as [S13] does
  ("read-only + WAL + query_only, so it won't block Devin CLI's writes"). One caveat: a read-only
  open of a WAL database still needs the `-shm` file. If the directory is not writable or `-shm`
  is missing, fall back to copying `sessions.db`, `-wal` and `-shm` into a temp dir and reading
  the copy. **No source states the journal mode** (WAL is only [S13]'s claim).

## 6. Support level

- **Legacy Cascade:** **experimental**, not partial. Decoding depends on an undocumented
  key and envelope and on reverse-engineered field numbers. Only user and agent text, the project
  and timestamps are reliably mapped. There is no resume. The store is frozen, so this gives
  search over old history only.
- **Devin Local / CLI:** **full** is justified by the documented resume, store path and env
  overrides, but the schema is undocumented and has to be reverse-engineered from a real
  `sessions.db` before the adapter is written. If that is not done before Milestone 5, ship it
  as partial.

## 7. Fixture plan

- **Cascade:** follow [S6]. Generate synthetic fixtures in a test helper: build a
  `CortexTrajectory` with a few user and planner steps, a workspace URI and a branch, then encrypt
  it with the AES-256-GCM envelope. Commit the generator rather than real `.pb` files (secret-free
  by construction). Add negative fixtures: tampered tag, truncated file, file shorter than 28
  bytes. Before relying on the generator, validate the decoder once against a real `.pb` from a
  machine that still has `~/.codeium/windsurf/cascade/`, without committing that file.
- **Devin CLI:** on a throwaway machine, run `DEVIN_SESSIONS_DIR=$(mktemp -d) devin` in a scratch
  repo for 2–3 short sessions covering a prompt, a shell command, a file edit and a code reply.
  Then dump the schema (`sqlite3 sessions.db .schema`) and commit the small db, after checking it
  holds no tokens. `DEVIN_SESSIONS_DIR` keeps the capture from touching the real store.

## Differences from plan.md and the mock

1. **The harness has been renamed and its agent replaced.** "Windsurf" is now Devin Desktop, and
   Cascade was removed on 2026-09-08 [S1]. The `wsf` row should read "Windsurf / Devin Desktop
   (Cascade legacy)".
2. **Support level:** the table says partial. The evidence supports **experimental** for the
   Cascade `.pb` store.
3. **Resume reason:** "Cascade has no CLI resume" is true but incomplete. Better wording: "Cascade
   is retired; old chats can only be migrated in Devin Desktop ('Continue in Devin Local')".
4. **A harness is missing:** Devin Local / Devin CLI (`sessions.db`, resume `devin -r {id}`) is
   not among the 22 harnesses. Since Sep 2026 it is where every new Windsurf/Devin Desktop session
   goes. Either add a new code (e.g. `dvn`, family to be decided: editors or oss/other), or have
   the `wsf` adapter read both stores and choose the resume per session.
5. **Mock store path:** the mock's `~/.codeium/windsurf/cascade` is **correct** for the legacy
   store. The mock's `.pb` files are not plain protobuf, though; they are encrypted. The mock's
   `model:'swe-1'` is plausible but unverified.

## Open questions and silent sources

- No first-party source documents the Cascade `.pb` encryption, key, schema, or the step
  variants for tools, commands and diffs.
- The Devin CLI `sessions.db` schema, journal mode, the exact standard-build path on macOS, and
  whether Desktop and CLI share one file are all undocumented.
- No source covers WSL.
- Whether Cascade conversations migrated with "Continue in Devin Local" stay as `.pb` files or are
  deleted after migration is undocumented. If both copies remain, the two adapters will produce
  duplicates; dedupe by title and timestamps.
