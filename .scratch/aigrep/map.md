# aigrep — Wayfinder map

Label: wayfinder:map

## Destination

The effort builds a working `aigrep` / `aig` (Rust + ratatui TUI plus a headless CLI, built with Nx, run with
`npx aigrep`, no install) that indexes the sessions of all 19 harnesses in
[`docs/design/plan.md`](../../docs/design/plan.md). Users can search them, read them, cd into the
project, and resume sessions. It's read-only, local-only, and redacts secrets.

This map's destination is **a buildable spec** (`.scratch/aigrep/spec.md`), not the build itself. The
map is done when nothing is left to decide before building. Then it **hands off** to the main flow:
`/to-spec` collapses the linked decisions into the spec, `/to-tickets` splits it into tracer-bullet
tickets under `.scratch/aigrep/issues/`, and `/implement` (one ticket per cleared session) or
`/implement-spec` builds them. The effort is done when `npx aigrep` works end to end from a real
release on macOS, Linux and Windows.

**Handoff gate:** [Reconcile the adapter table](issues/29-reconcile-adapter-table.md),
[Adapter trait and session model](issues/30-adapter-trait-and-session-model.md),
[Index design](issues/04-index-design.md) and [Exit actions](issues/05-exit-actions.md) are closed,
and every "Not yet specified" patch under "may still hold a decision" has either graduated into a
ticket and been resolved, or been judged settled enough for the spec.

**Handed off 2026-12-11:** the spec is [`spec.md`](spec.md), split into build tickets under [`../aigrep-build/issues/`](../aigrep-build/issues/). Next: `/implement` from ticket 01.

## Notes

- **UX source of truth.** The interactive prototype
  [`docs/design/Main.dc.html`](../../docs/design/Main.dc.html), the logo sheet
  [`docs/design/Logos.dc.html`](../../docs/design/Logos.dc.html), and the handoff docs
  [`docs/design/plan.md`](../../docs/design/plan.md) and
  [`docs/design/design.md`](../../docs/design/design.md) are canonical for every screen, glyph,
  colour, key and piece of copy. Never redesign UX in a ticket. If implementation exposes a UX gap,
  fix it in those files instead of starting a separate spec. The `.dc.html` files are a copy of the
  [design artifact](https://claude.ai/artifact/5wr7Lfg5tWtgYBmcumiodt): change the design **in the
  artifact first**, and sync it into `docs/design/` only once the user confirms it there
  (see [`docs/agents/design.md`](../../docs/agents/design.md)).
- **Mock data is not product data.** Store paths, counts and resume commands in the prototype are
  illustrative. The per-harness research tickets are the authority for real paths and commands.
- **Reference template: [tinesoft/aikill](https://github.com/tinesoft/aikill) (`develop`).** aigrep
  is a separate repo that mirrors aikill's tooling and pipeline as closely as makes sense (see
  [ADR 0001](../../docs/adr/0001-standalone-repo-port-by-copy-from-aikill.md)):
  - pnpm + Nx + `@monodon/rust`, fixed-release `nx.json` (`defaultBase: develop`, tag `v{version}`)
  - husky + commitlint + lint-staged
  - `ci.yml` on `develop`, `release.yml` on `main`
  - `tools/scripts/{build-artifacts.sh,check-release.sh,npm-publish.mjs}` and a thin
    `packages/aigrep/` npm shim
- **No shared code with aikill.** Port by copy: store-path knowledge from aikill's
  `.scratch/aikill/research/agent-path-*.md`, and theme, chrome, hit-testing, scroll and modals from
  `crates/aikill/src/{theme.rs,ui/*}`. Shared crates are out of scope (see below).
- **Crates.** `aigrep-core` holds the model, adapters, index, query and redaction, with no UI.
  `aigrep` is the binary: CLI (clap), TUI (ratatui + crossterm), config and theme. The 5 crates in
  `plan.md` collapse into these 2.
- **Names.** `aigrep` on crates.io and npm (both were free on 2026-12-10). It ships two binaries,
  `aigrep` and `aig`. The per-platform npm packages go under the `@aigrep/*` scope (`aig` is taken
  on both registries).
- **Platforms.** Same as aikill: linux x64/arm64 gnu (via `cross`), macOS x64/arm64, Windows x64
  msvc, plus MSI.
- **Locations.** Config goes in `~/.aigrep/config.toml` (theme, accent, project roots, saved
  searches). The index goes in the platform data dir (`dirs`). `AIGREP_HOME` overrides both, for
  tests and fixtures.
- **Orphan → aikill.** The orphan modal offers plain `npx aikill`, because aikill has no `--path`
  flag. A project filter for aikill is a separate request on the aikill repo.
- **Vocabulary.** [`GLOSSARY.md`](../../GLOSSARY.md). "Harness" is the tool. "Agent" is only the
  message role.
- **Plan, don't build.** Map tickets resolve decisions. The exceptions are the two execution
  tickets already closed ([Scaffold workspace](issues/01-scaffold-workspace.md),
  [CI and release pipeline](issues/02-ci-release-pipeline.md)) and the HITL task
  [Provision publishing](issues/03-provision-publishing.md). No new build tickets go on the map: the
  urge to build something means that piece has reached the edge of the map and belongs in the spec.
- **Commits.** Each resolved ticket ends with one conventional commit on `develop` (the ticket, the
  map and any docs it changed). Never push without the user asking. Research findings are committed
  under `.scratch/aigrep/research/`.
- **Skills to use.** `/grilling` + `/domain-modeling` for grilling tickets. `/research` for research
  tickets, run as subagents (each in its own worktree, findings copied into `.scratch/aigrep/research/`). `/prototype` when a UI question needs a throwaway check against the
  prototype. After handoff: `/to-spec`, `/to-tickets`, then `/implement` or `/implement-spec`, which
  drive `/tdd` and `/code-review`.

## Decisions so far

<!-- one line per closed ticket: gist + link -->

- [Harness store: Claude Code](issues/07-harness-store-claude-code.md): JSONL per session under
  `$CLAUDE_CONFIG_DIR|~/.claude/projects/`, with the project taken from each line's `cwd`;
  `claude --resume {id}` confirmed; full support. Skip `api-request-blob` records (duplicates).
  Subagent transcripts make false orphans.
- [Harness store: Zed](issues/18-harness-store-zed.md): one SQLite `threads.db` in the data dir (zstd JSON per row); project column added in 2026-02; no resume by id; research recommends **partial**, not experimental; messages have no timestamps.
- [Harness store: Mistral Vibe](issues/14-harness-store-mistral-vibe.md): `$VIBE_HOME|~/.vibe/logs/session/unified/<id>/` (3.x chunked store; 2.x legacy `messages.jsonl`); `vibe --resume {id}` confirmed; research recommends **partial**, not full (private store, 12 minor revisions).
- [Harness store: Gemini CLI](issues/09-harness-store-gemini-cli.md): JSONL per session under `$GEMINI_CLI_HOME|~/.gemini/tmp/<slug>/chats/`, with the project taken from `.project_root`/`projects.json`; `gemini --resume {uuid}` works only from the project dir; full support; never records a branch.
- [Harness store: Aider](issues/20-harness-store-aider.md): one append-only `.aider.chat.history.md` per project, split into sessions on `# aider chat started at`; resume restores the **whole file**, not one session (needs `{project}`/`{source_path}` templating, not `{id}`); partial, as planned.
- [Harness store: Codex CLI](issues/08-harness-store-codex.md): JSONL rollouts under `$CODEX_HOME|~/.codex/{sessions/YYYY/MM/DD,archived_sessions}/` (can be `.jsonl.zst`); `codex resume {id}` confirmed; full.
- [Harness store: goose](issues/27-harness-store-goose.md): SQLite `sessions.db` (XDG data dir on macOS too; `%APPDATA%\\Block\\goose` on Windows) plus legacy JSONL duplicates; the mock's resume is wrong, the real one is `goose session --resume --session-id {id}`; research recommends **partial**, not experimental.
- [Harness store: Continue](issues/28-harness-store-continue.md): JSON per session under `$CONTINUE_GLOBAL_DIR|~/.continue/sessions/`; no resume by id (`cn --fork {id}` copies one); research recommends **partial**, not experimental.
- [Secret redaction ruleset](issues/06-redaction-ruleset.md): ~30 rules (AI vendors, code hosts, cloud, SaaS, structural) + an entropy check on `*_KEY|TOKEN|SECRET=`, run as an Aho-Corasick keyword prefilter then candidate regexes; redact **before** indexing, and reveal re-reads the source store; regexes copied from gitleaks/ripsecrets (MIT), not trufflehog (AGPL).
- [Harness store: Kiro](issues/17-harness-store-kiro.md): one `kir` adapter over four store generations (`~/.kiro/sessions` V3, CLI 2.x files, CLI SQLite, IDE 0.x globalStorage); CLI sessions resume with `kiro-cli chat --resume-id {id}`, IDE sessions can't; partial; format undocumented (third-party readers).
- [Harness store: Qwen Code](issues/25-harness-store-qwen-code.md): JSONL per session under `~/.qwen/projects/<sanitized>/chats/` (not the mock's `~/.qwen/tmp`); `qwen --resume {id}` **exists** (plan.md says none); research recommends **full**, not experimental; doesn't share a parser with `gem`.
- [Harness store: Roo Code](issues/22-harness-store-roo-code.md): Cline-style per-task JSON under the editor's `globalStorage/rooveterinaryinc.roo-cline/tasks/`; the extension can't resume, but the `roo` CLI store can (`roo --session-id {id}`); partial; upstream archived 2026-05-15.
- [Harness store: Cline](issues/21-harness-store-cline.md): three stores (editor globalStorage `saoudrizwan.claude-dev`, `~/.cline/data/tasks`, SDK `~/.cline/data/sessions`), deduplicated by id; only the SDK store resumes (`cline --id {id}`); **imports Claude Code, Codex and opencode sessions**, which must be deduplicated.
- [Harness store: Factory Droid](issues/24-harness-store-factory-droid.md): JSONL per session under `~/.factory/sessions/<dashed-cwd>/<uuid>.jsonl` + a `.settings.json` sidecar (model); `droid --resume {id}` from the project dir; stays experimental (unofficial schema).
- [Harness store: Kilo Code](issues/26-harness-store-kilo-code.md): current: SQLite `~/.local/share/kilo/kilo.db` (opencode-fork schema) shared by all clients, resumable with `kilo -s {id}`; legacy Roo-style extension store with no resume; research recommends **full** (current store), not experimental.
- [Harness store: Antigravity](issues/10-harness-store-antigravity.md): three roots `~/.gemini/antigravity{,-cli,-ide}/`, read through readable `brain/<uuid>/…/transcript_full.jsonl` first and SQLite+protobuf `.db` second; legacy `.pb` is **encrypted** (don't ship decryption); the CLI resumes with `agy --conversation {id}`; research recommends **partial**.
- [Harness store: Copilot CLI](issues/11-harness-store-copilot-cli.md): one folder per session under `$COPILOT_HOME|~/.copilot/session-state/<uuid>/` (`events.jsonl` with a published schema + `workspace.yaml`); `copilot --resume {id}` confirmed; full.
- [Harness store: opencode](issues/19-harness-store-opencode.md): SQLite `opencode.db` with two schema generations (v1.2 `session/message/part`, v2.0 `session_v2/…`) plus legacy JSON `storage/`; migrations copy, so deduplicate newest-first; `opencode --session {id}` confirmed; full. **Contradicts `immutable=1`** for WAL stores.
- [Harness store: Windsurf](issues/16-harness-store-windsurf.md): **Windsurf is now Devin Desktop**, and Cascade was retired 2026-09-08. Old Cascade `.pb` files are encrypted with a key inside the app (decoding only through community reverse engineering) and can't be resumed. New sessions live in Devin CLI's `sessions.db` (`devin -r {id}`), which isn't in the 22. Research recommends Cascade **experimental**.
- [Harness store: Grok Build](issues/13-harness-store-grok-build.md): one folder per session under `$GROK_HOME|~/.grok/sessions/<url-encoded-cwd>/<id>/` (`summary.json` + ACP `updates.jsonl`); `grok --resume {id}` confirmed; full provisionally (2.x is closed source, layout unconfirmed).
- [Harness store: Copilot (VS Code)](issues/12-harness-store-copilot-vscode.md): `<VS Code user dir>/User/workspaceStorage/<hash>/chatSessions/<id>.jsonl` (a change log to replay since 1.109; `.json` before) + global empty-window and transferred sessions; remote sessions are stored on the **client**; no resume (fallback `code {project}`); partial.
- [Harness store: Cursor](issues/15-harness-store-cursor.md): main store is `~/.cursor/projects/<slug>/agent-transcripts/*.jsonl`, enriched from `state.vscdb` (`cursorDiskKV`) and `workspaceStorage`, plus the CLI `~/.cursor/chats/*/<id>/store.db`; IDE sessions can't resume, CLI ones can (`agent --resume {id}`); partial; **renamed to the "Grok Build" desktop app on 2026-11-30**.
- [Harness store: Amp](issues/23-harness-store-amp.md): **current Amp keeps no transcripts on disk** (server-side since the 2026-04 build); only leftover `<data>/amp/threads/T-*.json` from older installs remain; `amp threads continue {id}` (needs network); experimental, leftovers only.
- [Scaffold workspace](issues/01-scaffold-workspace.md): aikill tooling ported (pnpm + Nx 24.1.1 + `@monodon/rust` patch, husky/commitlint); crates `aigrep-core` + `aigrep`; `aig` is a second `[[bin]]` over a shared `aigrep::run()`, so every artifact must ship two executables; `plan.md` and the orphan modal now match the map.
- [CI and release pipeline](issues/02-ci-release-pipeline.md): aikill's `ci.yml`/`release.yml`, scripts, npm shim, MSI and `install.sh` ported. Every artifact ships `aigrep` + `aig`. CI gains a `cross-build` job (aarch64 cross + MSVC) so C deps fail before a tag. Nx Cloud token dropped; secrets are `NPM_TOKEN` + `CARGO_REGISTRY_TOKEN`. Fixed an npm-publish `mkdtemp` crash that aikill also has. No app icon yet.
- [Provision publishing](issues/03-provision-publishing.md): npm org `aigrep`; `NPM_TOKEN` (first publish only, expires ~2027-01-09) and `CARGO_REGISTRY_TOKEN` (expires 2037-12-10) are repo secrets; branches pushed. The first push to `main` accidentally tagged an empty 1.0.0 (undone, nothing published), so the **first release is now manual-only** (`workflow_dispatch` + `first_release`), and macOS builds moved off the retired `macos-14`. Cut 1.0.0 before the npm token expires, then switch npm to trusted publishing.
- [Index design](issues/04-index-design.md): SQLite in WAL mode, one writer thread, batched commits that stream to the TUI; FTS5 `trigram` with external content on redacted `messages` (64 KB cap per message); **redact before indexing**, and reveal re-reads the store; SQLite stores are read from a **snapshot copy**; rescan by store file (mtime, size) with a session-hash diff; the index **mirrors** the stores (deletions follow); `notify` watcher with a polling fallback; rebuild on schema change, never migrate; hit ranges computed in Rust for each match mode, with FTS5 only finding and ranking candidates.
- [Exit actions](issues/05-exit-actions.md): the `aig()` wrapper exports `AIGREP_CD_FILE` (which is also how aig detects the hook); the rc gets an `eval` line, or a static block for npx users, appended only once; resume runs shell-words argv after a `PATH` check (`exec` on Unix, spawn and wait on Windows) and leaves the shell in the project; new `resume_needs_project` flag for orphans; panes via tmux, zellij, Windows Terminal or WezTerm; editors on a GUI list are detached, others suspend the TUI; clipboard is arboard with OSC 52 (over SSH, with no display, and always on Linux); shells are zsh, bash, fish and pwsh only.
- [Reconcile the adapter table](issues/29-reconcile-adapter-table.md): 22 → **19** harnesses: sunset ones removed (Gemini CLI, Roo Code, Amp), Windsurf → **Devin `dvn`** (Cascade not read); support level measures reading only; **resume is per session** with a from-project flag; encrypted stores never decrypted; table ported into `plan.md`, `design.md` and the prototype, along with the Exit actions UI.
- [Adapter trait and session model](issues/30-adapter-trait-and-session-model.md): resume on static **store descriptors** (a session can only switch it off); `(harness, id)` keys with every duplicate copy kept and the best one `visible`; subagents are their own sessions in the parent's project; `project: Option` (`(no project)`, not an orphan); one role per message; an injected `Env` with core-made SQLite snapshots; a fixture tree under a fake home and a read-only guard test; written into `plan.md`'s *Data model* and *Adapter contract*.
- [Query grammar and ranking](issues/31-query-grammar-and-ranking.md): literal terms are ANDed within one message, with `"…"` for a phrase and `-term` dropping whole sessions; regex is one pattern and fuzzy one nucleo pattern; case-insensitive; the TUI ignores invalid tokens and the CLI exits 2; relevance is the best hit (`bm25`, nucleo, or hit count) × a 30-day-half-life recency factor that never drops below half; written into `plan.md`'s *Query language*. **The handoff gate is met:** next is `/to-spec`.

## Not yet specified

### May still hold a decision

None left. [Query grammar and ranking](issues/31-query-grammar-and-ranking.md) resolved the last open
item. The others were judged settled enough for the spec, and `/to-spec` takes their defaults from
`plan.md`, the prototype and aikill:

- **TUI model layer.** AppState, the event loop and the modal stack, ported from aikill's `app.rs`.
  [Index design](issues/04-index-design.md) settled streaming: the TUI re-queries on each
  `IndexProgress` commit event.
- **Headless CLI surface.** Use `plan.md`'s *Headless CLI*. `--json` fields follow the *Data model*.
  Invalid query tokens exit 2.
- **Testing strategy.** `insta` snapshots at 132×40 (as in aikill) and the `plan.md` performance
  budgets. [Adapter trait and session model](issues/30-adapter-trait-and-session-model.md) settled
  fixtures and the read-only guard test.

### Build only: goes straight into the spec

Nothing to decide here. These are listed so `/to-spec` doesn't drop them; they never become map tickets.

- **Adapters, batched by store shape** (JSONL/JSON files, VS Code `state.vscdb`, other SQLite,
  Markdown, protobuf). Order full → partial → experimental, as in `plan.md` milestone 5. Shape set by
  [Adapter trait and session model](issues/30-adapter-trait-and-session-model.md).
- **Screens.** Chrome and Start, then Results and Reader, then Split, Tree, Timeline, Sources and
  Splash. Port each from its `draw*()` in the prototype.
- **Docs.** README with screenshots and a demo GIF, CONTRIBUTING (`install.sh` already exists). Root `README.md`
  is also what release archives pick up (none exists yet).
- **App icons.** Export the logo sheet to `assets/icons/` (`.ico`, `.icns`, PNGs), then restore aikill's
  `build.rs`/`winres` exe icon, the MSI `Icon`/`ARPPRODUCTICON` and `[package.metadata.bundle]`.

## Out of scope

- **Shared crates with aikill** (`ai-adapters`, a UI kit). Ruled out by
  [ADR 0001](../../docs/adr/0001-standalone-repo-port-by-copy-from-aikill.md). Code is copied
  instead.
- **Semantic search** (`aig index --semantic`) and **`aig mcp`**. These are v1.1 features. v1 only
  stubs them with a message.
- **Archive mode** (keeping sessions after their harness deletes them; Claude Code deletes
  after 30 days by default). [Index design](issues/04-index-design.md) chose to mirror the
  stores for v1. An opt-in `keep_deleted` is a candidate for v1.1.
- **A `--path` filter in aikill.** That belongs to the aikill repo.
- **A cd hook for cmd.exe** (and nu, elvish, xonsh). cmd has no functions or rc file, and both ways to fake one (an `aig.cmd` that collides with npm's shim, or a registry `AutoRun` doskey macro) cost too much for v1. Those shells get the copy fallback. Ruled out in [Exit actions](issues/05-exit-actions.md).
- **Sunset harnesses** (Gemini CLI, Roo Code, Amp, Windsurf Cascade): no adapter, not even for leftover
  sessions. Ruled out in [Reconcile the adapter table](issues/29-reconcile-adapter-table.md); their research
  stays under `.scratch/aigrep/research/`.
- **Reading stores across WSL and Windows** (`/mnt/c/…` from WSL, `\\wsl$` from Windows). Each aig reads
  only the OS it runs on; a bridge is a v1.1 candidate. Ruled out in
  [Adapter trait and session model](issues/30-adapter-trait-and-session-model.md).
