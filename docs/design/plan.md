# Task: implement `aigrep` — a Rust + ratatui TUI to search past AI coding sessions

## Source of truth
- **Design prototype:** `docs/design/Main.dc.html`, an interactive HTML mock of a 132×40 terminal (also at
  https://claude.ai/artifact/5wr7Lfg5tWtgYBmcumiodt). Open it in a browser: press ` to jump to any screen,
  then use the real keys. Its drawing code uses `put/text/fill/box/inset/chip/bar/meter` on a cell buffer,
  plus a `reg(x,y,w,h,fn)` click registry. **It maps 1:1 onto ratatui**, so read the `draw*()` methods for
  exact cell geometry, glyphs, colours and copy.
- **Logo sheet:** `docs/design/Logos.dc.html`.
- **Sibling product:** [`aikill`](https://github.com/tinesoft/aikill) (same design system, separate repo).
  aigrep mirrors its tooling and release pipeline, and **copies** its UI building blocks where they exist
  (theme tokens, chrome, modal stack, hit-testing). No code is shared through a common crate (see
  `docs/adr/0001-standalone-repo-port-by-copy-from-aikill.md`).
- **Fidelity:** high. Cell geometry, glyphs, colours, copy and interactions are final. The fixed offsets in
  the mock exist only because its grid is fixed: use ratatui `Layout` constraints so everything degrades
  gracefully below 132×40, and set a sensible minimum size with a "terminal too small" message.
- **Mock data is not product data.** The session data, counts, store paths and resume commands in the mock
  are illustrative. Verify every harness's real storage location, file format and resume command before
  writing its adapter (see *Adapters*).

## Product summary
`aigrep` indexes every AI coding session stored on the machine, across multiple AI harnesses, and lets the user:
- search messages
- read transcripts
- `enter`: cd into the session's project folder when aigrep exits
- `r`: resume the session in its own harness
- open the folder in `$EDITOR` or a new tmux/zellij pane

It is **read-only** (never writes to harness stores), **local-only** (no network, except the model download
that enables semantic search, on explicit request: ADR 0004), and **redacts secrets** in all output by
default.

## Architecture (Rust workspace in its own Nx repo, two crates)
- **`aigrep-core`** (library, no UI):
  - **Model and adapters:** one adapter per harness. It discovers stores and parses them into the model,
    and knows support level, resume command and the reason resume is unavailable.
  - **Index:** SQLite + FTS5 (via `rusqlite`, bundled).
    - FTS5 `trigram` table with external content on redacted `messages`. Hit ranges are computed in Rust
      for each match mode.
    - Incremental: re-parse only store files whose (mtime, size) changed, and rewrite only the sessions
      whose hash changed. Sessions in a store that can't be read or listed stay as they are. A removed
      session (one its harness no longer keeps) stays, marked, unless
      `[index] removed = "delete"`; `aigrep index --prune` drops them on request.
    - Never migrated: a new format rebuilds it from the stores. A rebuild that would drop removed sessions
      (or ones in a store that can't be read now) asks first, and is refused without a terminal or `--yes` (ADR 0007).
    - WAL mode with one writer thread and batched commits, which the TUI sees as they stream in.
    - A `notify`-based watcher keeps it live while the TUI runs.
    - The index lives in the platform data dir (`dirs`), never inside harness folders.
  - **Query:** query parser, facet filtering, ranking (BM25 from FTS5 plus a recency boost), and
    literal/regex/fuzzy matching.
  - **Redaction** of secrets before anything is indexed or shown.
- **`aigrep`** (binary crate):
  - CLI (clap): TUI by default, headless flags, `init`, `index`.
  - TUI: ratatui + crossterm, mouse capture, one `draw_*` per screen. Shared chrome: header, query bar, hint
    row, status bar, toast, modal stack.
  - Config and theme.
  - It builds **one binary**, `aigrep`, a thin `main` over `aigrep::run()`.

Names and locations:
- `aigrep` on crates.io and npm. Per-platform npm packages live under the `@aigrep/*` scope.
- Config: `~/.aigrep/config.toml` (theme, accent, project roots, saved searches). Index: the platform data
  dir. `AIGREP_HOME` overrides both (tests, fixtures).

Streaming: the TUI must be usable while indexing runs. Results include whatever is already indexed, and the
splash can be skipped with `esc`.

## Data model
Decided in [Adapter trait and session model](../../.scratch/aigrep/issues/30-adapter-trait-and-session-model.md).
All times are stored in UTC and shown in local time. Fields marked `?` are `Option`.
```rust
enum HarnessId { Cla, Cdx, Agy, Cpc, Cpv, Grk, Vib, Cur, Dvn, Kir, Zed, Opc, Aid, Cln, Fdr, Qwn, Kil, Gse, Cnt }
enum Support { Full, Partial, Experimental }        // ● good / ◐ warn / ○ dim
enum Role { User, Agent, Tool, Shell, Diff, Code }  // ▸ accent-bold / ◇ info / ⚙ dim / $ good / ± warn / ‹› dim

// static, one per harness, in table order; the Adapters table below is this data
struct AdapterInfo { id: HarnessId, name: &'static str, family: Family, support: Support, stores: &'static [StoreDesc] }
struct StoreDesc {
    id: &'static str,             // "cli", "ide", "legacy", "sdk", …
    label: &'static str,          // shown in Sources
    priority: u8,                 // which copy of a duplicated session wins (higher wins)
    resume: ResumeSpec,
}
enum ResumeSpec {
    Command { template: &'static str /* {id} {project} {source_path} */, from_project: bool },
    Unavailable { reason: &'static str },
}

struct SessionKey { harness: HarnessId, id: String }
struct Session {
    key: SessionKey, synthetic_id: bool,           // Aider: <8 hex of blake3(source_path)>-<YYYYMMDDTHHMMSS>[-n]
    store: &'static str,                           // StoreDesc.id
    source_path: PathBuf,                          // the store file this copy came from
    project: Option<PathBuf>,                      // None: "(no project)", never an orphan
    title: Option<String>,                         // redacted; indexed and in --json/export, not shown in the TUI
    branch: Option<String>,
    models: Vec<String>,                           // distinct, most used first
    started: DateTime<Utc>, updated: DateTime<Utc>, // required: harness time → store row time → file mtime
    kind: SessionKind,                             // Main | Subagent
    parent: Option<SessionKey>,                    // subagents
    forked_from: Option<SessionKey>,               // recorded only
    imported_from: Option<SessionKey>,             // Cline imports; both sessions are kept
    resume_off: Option<String>,                    // reason that switches off the store's resume for this session
    messages: Vec<Message>,
}
struct Message {                                   // exactly one role: adapters split mixed records in order
    idx: u32, role: Role, ts: Option<DateTime<Utc>>, model: Option<String>,
    text: String, lang: Option<String>, files: Vec<PathBuf>,
}
struct Hit { session: SessionKey, msg_idx: u32, ranges: Vec<Range<usize>>, score: f32 }
```
- **Resume** = the session's `StoreDesc.resume`, unless `resume_off` is set. A session can only switch resume
  off, never add one. `from_project` is the `resume_needs_project` flag of the orphan modal. A `from_project`
  session with no project can't resume ("no project recorded"), nor can a removed one ("removed from its
  store").
- **Subagents** are their own sessions (`kind: Subagent`, `parent`), searchable and counted. They take the
  parent's project, so deleted worktrees don't make false orphans, and their resume is off ("subagent · resume
  the parent session"). The reader header shows `↳ subagent of <parent id>`.
- **Forks** are `Main` sessions; each indexes only its own file's messages, not the prefix it inherits.
- **Duplicates within a harness:** the index keeps every copy, keyed by `(harness, id, store file)`. After each
  batch the writer marks the highest-priority surviving copy `visible`; queries see only visible copies.
  A session is removed only once every copy is gone, and then keeps one row.
- **No project:** grouped under `(no project)`; cd, editor and pane are off; `project:` facets never match.
- `duration` is derived (`updated - started`). The `model:` facet matches if any message's model matches.
- **Orphan** = the project folder is missing. It isn't stored: the TUI and CLI `stat` each distinct project
  at startup, and a failed `enter`/`r` opens the orphan modal.

### Adapter contract
```rust
trait Adapter: Sync {
    fn info(&self) -> &'static AdapterInfo;
    fn discover(&self, env: &Env) -> Vec<StoreFile>;                 // the rescan units
    fn read(&self, file: &StoreFile, env: &Env, out: &mut dyn Sink); // emits Session | AdapterWarning
}
enum AdapterWarning { UnknownSchema { version: String }, Encrypted { count: u32 },
                      ParseErrors { count: u32, first: String }, StoreUnreadable { path: PathBuf, why: String } }
```
- `Env` (home, data, config and editor dirs, env vars) is injected; adapters never read the real environment.
- The core makes the SQLite snapshot copy and passes its path to `read`. One scoped thread per adapter feeds the
  writer's channel. A parse error skips the record or session, never the adapter. Warnings are aggregated per
  adapter for Sources.
- Shared formats are plain modules (`formats::cline_tasks` for `cln` and `kil` legacy, `formats::opencode_db`
  for `opc` and `kil`), with no adapter inheritance. A static registry lists the adapters in table order.
- Each aigrep reads only the OS it runs on (no WSL ↔ Windows bridge in v1).
- **Fixtures:** `crates/aigrep-core/tests/fixtures/<code>/home/…` copies the real layout under a fake home,
  one folder per store generation, captured from real runs where possible and scrubbed (fake tokens that match
  the redaction rules). Each adapter has an `insta` snapshot of its parsed sessions.
- **Read-only guard test:** copy every fixture to a temp dir, make it read-only recursively (directories too),
  run a full index through the real writer, then assert the tree manifest (paths, sizes, mtimes, hashes) is
  identical and no file appeared. It runs on Linux, macOS and Windows CI.
`Family`: Anthropic, OpenAI, Google, GitHub, xAI, Mistral, Editors, Open-source/other.

## Adapters (19, all in the MVP)
For each adapter: verify the real store path(s) and format on macOS, Linux and Windows/WSL; parse
defensively; mark unknown schema versions with an adapter warning (shown in Sources) instead of failing.
Add fixture-based unit tests per adapter. The per-harness research tickets
(`.scratch/aigrep/issues/07-…28-harness-store-*.md`) hold the verified paths, formats and commands; the
table below only summarises them.

**Support level** measures reading only, not resume: **full** = a documented or open-source, stable format
that gives roles, project and timestamps; **partial** = readable, but key fields are missing, some of its
stores can't be read, or the schema is private and changes often; **experimental** = a reverse-engineered
or unofficial schema.

Resume is per session. "From project" means the command works only when run in the session's project
folder, so an orphan can't resume it in `~`. Placeholders are `{id}`, `{project}` and `{source_path}`.

| code | harness | family | support | main store | resume | from project | no-resume reason |
|---|---|---|---|---|---|---|---|
| cla | Claude Code | anthropic | full | `$CLAUDE_CONFIG_DIR\|~/.claude/projects/` | `claude --resume {id}` | yes | — |
| cdx | Codex CLI | openai | full | `$CODEX_HOME\|~/.codex/{sessions,archived_sessions}/` | `codex resume {id}` | no | — |
| agy | Antigravity | google | partial | `~/.gemini/antigravity{,-cli,-ide}/` | CLI: `agy --conversation {id}` | yes | desktop sessions reopen in the app only |
| cpc | Copilot CLI | github | full | `$COPILOT_HOME\|~/.copilot/session-state/` | `copilot --resume {id}` | no | — |
| cpv | Copilot VS Code | github | partial | `<VS Code user dir>/User/workspaceStorage/*/chatSessions/` | none | — | no resume by id · open the project in VS Code, then its chat history |
| grk | Grok Build | xai | full (provisional) | `$GROK_HOME\|~/.grok/sessions/` | `grok --resume {id}` | no | — |
| vib | Vibe | mistral | partial | `$VIBE_HOME\|~/.vibe/logs/session/unified/` | `vibe --resume {id}` | no | — |
| cur | Cursor | editors | partial | `~/.cursor/projects/*/agent-transcripts/` + `state.vscdb` + CLI `~/.cursor/chats/` | CLI: `agent --resume {id} --workspace {project}` | no | editor sessions reopen in the editor only |
| dvn | Devin | editors | experimental | Devin CLI `sessions.db` (`~/.local/share/devin/cli/`, `%APPDATA%\devin\cli\`) | `devin -r {id}` | no | — |
| kir | Kiro | editors | partial | `$KIRO_HOME\|~/.kiro/sessions/` (+ older CLI and IDE stores) | CLI: `kiro-cli chat --resume-id {id}` | yes | IDE sessions reopen in the IDE only |
| zed | Zed | editors | partial | `<data dir>/threads/threads.db` | none | — | no resume by id · Zed reopens the project only |
| opc | opencode | oss | full | `~/.local/share/opencode/opencode.db` (+ legacy `storage/`) | `opencode --session {id}` | no | — |
| aid | Aider | oss | partial | `<project>/.aider.chat.history.md` under the roots | `aider --restore-chat-history --chat-history-file {source_path}` (restores the whole file) | yes | — |
| cln | Cline | oss | partial | `~/.cline/data/{sessions,tasks}/` + editor `globalStorage/saoudrizwan.claude-dev/` | SDK store: `cline --id {id}` | yes | editor tasks reopen from the task history panel |
| fdr | Factory Droid | oss | experimental | `~/.factory/sessions/<dashed-cwd>/` | `droid --resume {id}` | yes | — |
| qwn | Qwen Code | oss | full | `~/.qwen/projects/*/chats/` | `qwen --resume {id}` | yes | — |
| kil | Kilo Code | oss | full | `~/.local/share/kilo/kilo.db` (+ legacy extension tasks) | `kilo -s {id}` | yes | legacy extension tasks reopen from the task history panel |
| gse | goose | oss | partial | `~/.local/share/goose/sessions/sessions.db` (`%APPDATA%\Block\goose\…` on Windows) | `goose session --resume --session-id {id}` | yes | — |
| cnt | Continue | oss | partial | `$CONTINUE_GLOBAL_DIR\|~/.continue/sessions/` | none | — | no resume by id · `cn --fork {id}` copies it into a new session |

- **Not supported** (sunset, decided in
  [Reconcile the adapter table](../../.scratch/aigrep/issues/29-reconcile-adapter-table.md)): Gemini CLI
  (moved to Antigravity CLI), Roo Code (archived upstream), Windsurf Cascade (retired, replaced by Devin)
  and Amp (no local transcripts since 2026-04).
- **Encrypted stores are never decrypted.** Antigravity's legacy `.pb` conversations are counted and shown
  as a Sources warning, not indexed.
- **Sources notes:** Cursor is now the "Grok Build" desktop app (its stores did not move); `dvn` covers Devin
  Desktop (formerly Windsurf) and Devin CLI.
- Session discovery covers standard home locations, OS editor storage, project-local folders under
  configurable roots, and WSL on Windows.
- **Read SQLite stores from a snapshot copy** (`db` + `-wal` + `-shm` copied into a temp dir under the data
  dir), so running editors are never locked or modified. `immutable=1` can read torn pages, and `mode=ro` can
  create a `-shm` file next to the store.

## Query language
- Free text, `"exact phrase"`, `-term`.
- Facets `key:v1,v2`, negated with `-key:`. Keys: `harness`, `role`, `after`, `before`, `project`,
  `branch`, `model`, `removed`.
  - `harness` takes codes (`cla,cdx`).
  - `role` takes `user|agent|tool|shell|diff|code`.
  - `after`/`before` take durations (`7d`, `30d`, `90d`) or ISO dates.
  - `removed` takes `yes|no`; without it, removed sessions show.
- Match modes (`tab` cycles): `literal → regex → fuzzy → semantic`. Semantic (v1.1,
  [spec](../../.scratch/semantic-search/spec.md)) joins the cycle once `aigrep index --semantic` has run;
  until then it is drawn faint and skipped by `tab`, and clicking it shows the toast
  "semantic search is off · enable with aigrep index --semantic".
- Highlighting in the query bar:
  - facet keys: accent bold
  - valid values: fg
  - invalid values or tokens: bad
  - free text: fg, or info in regex mode
- An invalid regex shows `error` in the hit count and a `bad` inset on the query box.
- Grammar per match mode (facets are parsed in every mode):
  - **literal:** free-text terms are ANDed within one message, in any order; `"…"` is an exact
    phrase; `-term`/`-"phrase"` drops every session that contains it anywhere.
  - **regex:** the rest of the free text is one pattern, spaces included; no quoting, no `-term`; a
    `word:` token with an unknown key is regex text.
  - **fuzzy:** the rest is one nucleo pattern (whitespace-separated atoms must all match).
  - **semantic:** the rest is matched by meaning against user and agent messages only; Facets and
    `-term`s work as in literal mode. A message is a hit above the Semantic model's similarity threshold
    or on a literal match, at most 200 by similarity (the count then reads `≤200`); literal matches
    are highlighted. In the TUI it runs on enter or a 300 ms pause, not on every key (ADR 0005).
  - Case-insensitive everywhere; `(?-i)` opts in to case sensitivity in regex mode.
- Invalid tokens: the TUI shows them in `bad` and ignores them (only an invalid regex stops the
  search); the headless CLI prints an error to stderr and exits 2.
- Ranking: a session's relevance is its best hit's score × the recency factor
  `0.5 + 0.5·2^(−age_days/30)`. The hit score is `bm25()` in literal mode and the nucleo score in fuzzy
  mode; regex mode and queries under 3 characters use the session's hit count. Semantic mode fuses the
  similarity and bm25 ranks (ADR 0006, spec "Ranking"). Groups are ordered by
  hit count. The `relevance` bar is relevance ÷ the best relevance in the results.

## Screens (see the matching `draw*` in the prototype)
**Screen grid:** header row 0 · query box rows 2–6 · content rows 8–35 · key hints row 37 · status row 39.
Side margins are 3 columns.

**Shared chrome**
- **Header** (`drawHeader`), on `headerBg`:
  - inline mark `(◉)╲`, with parens faint, `◉` accent bold, `╲` dim
  - `aigrep` in accent bold, then `›`, then `npx @aigrep/cli`
  - index summary, faint
  - right side: `<n>/4  <View>` (or `⌕ Search` / `◫ Sources` / `≣ Transcript`) + `◖ dark`/`◗ light` +
    `◆ <accent>`; theme and accent are clickable
  - **Omit** the prototype's "` screens" jump picker: it is a review tool, not a feature.
- **Query box** (`drawQuery`): 5 rows, titled `search` or `search · typing`.
  - `⌕` prompt and the highlighted query.
  - Mode switch `literal · regex · fuzzy · semantic` (the active mode on `sel`; semantic faint while off),
    then `│`, then `<n> hits`, followed by ` · partial` in warn in semantic mode while Semantic coverage
    is below 100%.
  - Bottom-border insets:
    - left, focused: `enter run · tab mode · ctrl-u clear · esc leave`; in semantic mode
      `enter search (or pause) · tab mode · ctrl-u clear · esc leave`
    - left, unfocused: `/ to type · facets: …`
    - right: `semantic off · enable with aigrep index --semantic` (faint), `semantic · english · 82%
      covered` (warn) while catching up, `semantic · english` (faint) when on
  - The start screen's big box carries the same states on its bottom border: `semantic off · aigrep
    index --semantic`, `semantic · 82% covered`, `semantic · english`.
  - The block cursor blinks.
- **Key hint row** (`drawHints`): context-sensitive.
  - Disabled actions are drawn faint with the reason, e.g. `r resume (reopens in the editor only)`.
  - On an orphaned result, `enter` shows `(folder deleted)`.
  - `? help` is right-aligned.
- **Status bar** (`drawStatus`): `⌕ hits · ≣ sessions · ◫ projects · ◉ n/19 harnesses`, then
  `index ████ 97% · 2m ago`, and right-aligned `read-only · redaction on` (redaction state in warn when
  revealed). While semantic search catches up, the index bar shrinks to 6 cells and the text reads
  `97% · semantic 82%` (the semantic part in warn).
  - Each stat is clickable: hits → Results, sessions → Timeline, projects → Tree, harnesses → Sources.
- **Toast** (`drawToast`): 3-row box at the bottom right (row 32), icon `✓` good / `⚠` warn / `›` info,
  auto-dismiss after ~2.6 s.

**0. Start screen** (`drawHome`): shown when there is no query.
- Lens art, wordmark `a i g r e p`, tagline.
- A 108×7 search box titled `search <N> sessions · <n> harnesses`, with the modes on its bottom border.
- A facet cheat line.
- Three suggestion columns: `▍ try`, `▍ saved` (★ warn), `▍ recent` (◷ + relative time), each entry
  syntax-highlighted.
- `or browse everything  1 results  2 split  3 tree  4 timeline  S sources`.
- Keys: `↑↓` picks a suggestion, `enter` searches (empty query → last/default query), and with an empty
  query `1–4`/`S`/`?`/`:` act directly.
- `esc` on an empty query in any layout returns here.

**1. Results** (`drawResults`, default layout)
- Main box (content height − 8), titled `Results · grouped by <g> · <sort>`, with the inset
  `g group · o sort`.
- Column header on `panelAlt`: `harness › session › hit`, `time`, `relevance`. The active sort column is in
  accent.
- Rows:
  - **Group:** `▾/▸` + chip + name bold + support dot + family (faint), with right-aligned
    `N hits · M sessions`. The chip is clickable and toggles a `harness:` facet.
  - **Session:** `▾/▸` + date time (dim) + project (info, or bad if orphaned) + `⎇ branch`, with
    right-aligned short id, `✗ folder deleted` or `⊘ removed` + hit count.
  - **Hit:** role glyph + one-line snippet, match in accent bold + time + 8-cell `▰▱` relevance meter.
  - **More:** `… N more sessions   l load 5 more`. Default: 3 sessions per group.
- Accent scrollbar on the right border. Empty, no-hit and regex-error states are in the prototype.
- **Detail strip** below a hairline: `▍ context ±3 · chip · project · id · msg i/n`, right-aligned
  `v open transcript`, then 7 message rows (time, glyph, text). The selected message is on `sel`; tool
  calls are faint and end in `▸`.
- **Lower band**, three blocks:
  - `By harness`: top 5 chips with bars in the chip colour, and `+N more harnesses`
  - `Index`: sessions, removed (`⊘ N kept`), on disk, updated, watching (spinner, good), semantic: `off` (faint),
    `⠋ english · 82%` (spinner, warn) while catching up, `english · 77 MB` (model and disk space) when on
  - `Same thing, headless`: `$ npx @aigrep/cli "retry" --harness cla --json`,
    `$ npx @aigrep/cli --file src/auth.rs`, `$ npx @aigrep/mcp`, each with what it does on the line below
- Grouping `g`: harness → project → day → none. Sort `o`: relevance → newest → oldest.
- `h/l` fold and unfold, `n/N` jump between hit rows.

**2. Split** (`drawSplit`)
- Three panes: facets (30), hits (50), live transcript (rest).
- Facets: sections `▍ harness / role / date / project`, `[✓]` checkboxes and `(•)` radios for date, each
  with counts. Toggling rewrites the query text.
- `f` or `←/→` moves focus between panes; the focused pane gets an accent border.
- Transcript pane header: chip + path + branch, then id · date · duration.

**3. Tree** (`drawTree`)
- A 76-wide tree: harness → project → session → hit.
- Right column:
  - `Project` (14 rows): path; status `● exists` / `✗ orphaned · folder deleted`; branch; last session;
    session count across harnesses; actions `[enter] cd [r] resume [e] editor [o] pane`, disabled when not
    available. Below them: the resume command, the reason it's unavailable, or `[a] clean up leftovers with
    aikill`.
  - `Saved & recent searches`: ★ saved and ◷ recent, click to load; `ctrl-s` saves the current query.

**4. Timeline** (`drawTimeline`)
- Top block (16 rows): day rows against a 0–24 h axis with ticks every 3 h. Session blocks `█` are drawn in
  the chip family colour, width proportional to duration, minimum 2 cells. The selected block is accent with
  a label. Weekends are faint. The right column shows `sessions · hits`. The bottom border carries the family
  colour legend.
- Below: the selected session's header and hit list, plus an actions line.
- Keys: `↑↓` day, `←→/h l` session.

**Sources** (`S`, `drawSources`)
- A 19-row table: chip, name, support (dot + word), store (info), sessions, size, indexed, status
  (`✓ ok`, `⠹ indexing`, `⚠ adapter`, `not found` faint). Not-found rows are entirely faint, with dimmed
  chips.
- Detail block for the selected row: family + support, store, `reads` (what this support level extracts),
  resume command (with "from the project folder only") or reason, a note where the table has one, and
  status or warning text.
- `enter` reindexes that harness. `D` cleans up removed sessions; the title bar counts them, and the detail
  block counts the harness's own.

**Transcript reader** (`v`/`space`, `drawReader` + `drawTranscript`)
- Header: chip, name, project, branch, model, date, duration; `hit i/n` and `n next / N prev` on the right;
  `id · N messages · resume: <cmd or n/a — reason>`.
- Body is at most 112 columns wide:
  - Role glyph gutter. Each message head is `you` / agent name, with time and `◆ hit`.
  - Prose is word-wrapped.
  - Tool calls are one faint line, `▸ collapsed`.
  - Shell: `$ cmd` bold, output dim.
  - Diff: `+` good / `-` bad, on `panelAlt`.
  - Code: `<file> · <lang>`, on `panelAlt`.
  - The current message is on `sel` with `▌`; its continuation lines get `▏`.
- Hit map on the right edge: `◆`/`◇` + time, clickable.
- Keys: `n/N`, `j/k`, `PageDown`/`space`, and all the hit actions.

**Splash** (`drawSplash`; first run, and `ctrl-r`)
- Lens art, wordmark, tagline.
- 64-cell `[█░]` progress bar with a percentage.
- `indexing X of Y sessions · n of 19 harnesses`.
- A streaming log of the last 14 lines: `✓`/spinner + chip + store path + `N sessions` / `scanning…`.
- Footer: `esc start searching now`.
- Moves on automatically when complete.

**Lens art**: 5 lines. Ring, face `◉ ▲ ◉` in accent bold, mouth `▁▁▁▁▁` in fg, handle `▙ ▜▙` in accent.
Copy it exactly from `lensArt()`.

## Modals (`drawModal`)
Every modal is centred over the frame dimmed 45% toward the background (50% in light theme), with a `panel`
fill and an accent border. Clicking outside closes it; `esc` closes any modal.

| Modal | Size | Contents | Keys |
|---|---|---|---|
| **Resume** | 84×14 | chip/name/date/messages; `command` on panelAlt (`$` good); `in` path `● exists`; branch; "runs in: this terminal · aigrep exits first"; read-only note | `[enter] resume [o] in a new pane [c] copy command [esc]` |
| **Orphan** | 84×17 | gone path in bad; last seen; sessions stay searchable; cd/editor/pane are off; `▍ clean up with aikill` + `$ npx aikill` (aikill has no path filter); when the session resumes only from its project folder, `[r] resume in ~` is faint with `<harness> resumes only from the project folder` | `[a] copy aikill command [r] resume in ~ [y] copy path [esc]` |
| **Export to Markdown** | 84×17 | session, target file `~/Downloads/<date> <project> <harness> <id>.md`; options: include tool calls, include shell output, keep secrets redacted (when off: warn + "⚠ secrets will be written in clear text"), bold every hit, YAML front matter; preview | `↑↓ space enter esc` |
| **Reveal secret** | 84×14, warn border | which message holds it; `VAR=sk-…████████`; scrollback warning; redaction returns when you leave the session | `enter esc` |
| **Shell hook setup** | 86×17 | shell tabs zsh/bash/fish/pwsh (first tab: the shell in `$SHELL`, always pwsh on Windows); rc file comment; the line (`eval "$(aigrep init zsh)"` / `aigrep init fish \| source` / `Invoke-Expression (& aigrep init pwsh \| Out-String)`); what it does; "without it: y still copies the path" | `[enter] append to <rc> [c] copy [tab] shell [esc] not now` |
| **Clean up removed sessions** | 84×15, warn border | how many, per harness; what `removed` in the config does next; also asked when Settings switches it to `delete`, then counting those no rescan has marked yet | `[enter] drop N sessions [esc] keep them` |
| **Rebuild** (at launch, before the index opens) | 88×17, warn border | what a rebuild drops, per harness, how many are in a store that can't be read now (one row more), and what it reads again; asked again if more is at stake by the time it starts; the export writes one Markdown file per removed session to a folder picked next (default `~/Downloads/aigrep-removed`). The export shows its progress. A damaged index can't be exported | `[enter] export, then rebuild [r] rebuild without exporting [q] quit` |
| **Help** | 104×28 | two columns of groups: Search, Move, Read / Act on a hit, Look, Facets; copy them from the prototype | `esc` |
| **Quit** | 56×8 | "Nothing was changed — aigrep is read-only." (or "aigrep only added the shell hook to <rc>." after an append) plus `on exit cd <path>` when a cd is pending | `[q] quit [esc] stay` |

## Actions and behaviour
- **`enter` (cd).**
  - If the project is orphaned, open the orphan modal.
  - If the hook isn't in the rc, open the shell-hook modal. After `enter` appends it, copy the path and toast
    `added to <rc> · path copied · start aigrep in a new shell`.
  - If the hook is in the rc but this aigrep didn't start through it (`AIGREP_CD_FILE` unset), copy the path
    and toast `this aigrep didn't start through the hook · path copied · run "aigrep"`.
  - Otherwise store a pending cd and toast `on exit your shell will cd <path> · q to quit now`.
  - On exit, aigrep writes the path to the temp file the `aigrep()` wrapper reads, and the wrapper runs `cd`.
    `aigrep init <shell>` prints that wrapper.
  - After quitting, print a one-line summary to stdout: `aigrep · N hits in M sessions · read-only, nothing
    changed`, ending `· added hook to <rc>` instead when this run appended the hook, plus `· cd <path>` when a
    cd is pending. Details in [Exit actions](../../.scratch/aigrep/issues/05-exit-actions.md).
- **`r` (resume).** Orphaned → orphan modal. The session can't resume → warn toast with the reason. Otherwise the
  resume modal. On confirm: restore the terminal, `chdir` to the project, and `exec` the harness command
  (`w` runs it in a new tmux/zellij pane instead).
- **`e`** opens `$EDITOR`/`$VISUAL` on the folder. **`w`** opens a new pane in it (tmux, zellij, Windows
  Terminal or WezTerm); without one, `w` is faint with `needs tmux, zellij, Windows Terminal or WezTerm`.
- **Copy actions** go through the clipboard (arboard, falling back to OSC 52):
  - `y` copies the path
  - `c` copies the nearest code block or diff after the hit
  - `p` copies the nearest preceding user prompt
- **`x`** opens the export modal. **`R`** toggles reveal (modal first; any toggle shows a toast).
- **Global keys:** `/` focus query · `tab` mode · `ctrl-u` clear · `1–4` layouts · `S` sources ·
  `v`/`space` reader · `f` facets (jumps to Split) · `g` group · `o` sort · `t` theme · `A` accent
  (teal → indigo → amber) · `:` or `` ` `` command palette · `H` start screen · `?` help · `q` quit · `ctrl-r` splash/reindex · `esc` back
  (reader/sources → previous layout; empty query → start).
- **Mouse:** every row, chip, facet, stat, mode, suggestion, header toggle and modal key is clickable.
  Rebuild a hit-test list each frame, like `reg()` in the mock.
- **Secrets:** detect them with a ruleset (API-key prefixes like `sk-`, `ghp_`, `xai-`, AWS keys, JWTs,
  high-entropy `*_KEY=`/`*_TOKEN=` values). Render them everywhere (lists, reader, export, `--json`) as
  `xxx…████████`. Never log them.

## Design tokens (identical to aikill)
| token | dark | light |
|---|---|---|
| bg | #101013 | #f4f1ea |
| panel | #16161b | #fbf9f4 |
| panelAlt | #1c1c23 | #efece4 |
| fg | #d7d7dc | #2c2a26 |
| dim | #8b8b95 | #76726a |
| faint | #5b5b65 | #a8a397 |
| border | #2c2c35 | #ddd8cc |
| sel | #23232e | #e8e3d6 |
| selFg | #f0f0f5 | #1b1a17 |
| good | #84d48f | #2f8a3f |
| warn | #e3b673 | #a9701a |
| bad | #ef8c7d | #cb5341 |
| info | #7cc2e8 | #2f76a8 |
| headerBg | #0b0b0e | #ebe7dd |

- **Accents (dark / light):** teal `#5fd6bf`/`#1c9685` (default), indigo `#93a4ff`/`#5159d4`, amber
  `#e6b552`/`#b07414`.
- Use 24-bit colour with an ANSI-16 fallback. Remember theme and accent in `~/.aigrep/config.toml`.
- **Chips:** ` xxx ` bold, with fg/bg from the `H` table in `Main.dc.html` (keys `d` = dark, `l` = light).
  Copy all 19 pairs exactly. Chips for not-found harnesses are blended 55% toward the background.
- **Glyphs:**
  - borders `╭╮╰╯─│`, titles `┤ title ├`
  - selection `▌`, sections `▍`, fold `▾/▸`
  - bars `█░`, meters `▰▱`
  - spinner `⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏`
  - branch `⎇`
  - stats `⌕ ≣ ◫ ◉`
  - No emoji anywhere.

## Headless CLI (same index, no TUI)
- `aigrep "<query>" [--harness cla,cdx] [--role user] [--after 30d] [--project p] [--json] [--limit N]`
  prints grouped plain text, or JSON lines when `--json` is given.
- `aigrep --file <path>` lists sessions that touched a file.
- `aigrep init <zsh|bash|fish|pwsh>` prints the shell hook.
- `aigrep index [--rebuild] [--prune] [--yes] [--semantic [--semantic-model english|multilingual|<path>]]
  [--no-semantic]`: `--semantic` confirms, downloads the Semantic model once and embeds every user and
  agent message, with progress on stderr; `--no-semantic` deletes the model and vectors (v1.1);
  `--prune` drops removed sessions once confirmed.
- `--yes`, on every command that opens the index, agrees to drop removed sessions; with `--semantic` it
  agrees to the download only, unless `--rebuild` is given too. Without it and without a terminal,
  `--prune`, or any command whose rebuild would drop removed sessions, refuses and exits 2.
- `aigrep "<query>" --mode semantic` embeds any message still missing a vector, then answers; `--json`
  adds `similarity` per hit. Without the model it exits 2 with the enable hint.
- `aigrep sources [--json]`: also counts the removed sessions, per harness and in all.
- The MCP server: its own package (`npx @aigrep/mcp`, crate `aigrep-mcp`), not an `aigrep` subcommand.

## Milestones (deliver and demo each before moving on)
1. Workspace, model, SQLite index, query parser + tests; adapters for cla, cdx, opc, plus a fixture corpus.
2. TUI chrome, Start, Results, Reader, toasts, help/quit modals, themes/accents, mouse.
3. Actions: cd hook + `init`, resume, editor, pane, copy, export, redaction + reveal, orphan → aikill.
4. Split, Tree, Timeline, Sources, Splash, watch mode, incremental indexing.
5. All remaining adapters (full → partial → experimental), each with fixtures and a Sources status.
6. Headless CLI, `npx @aigrep/cli` packaging (prebuilt per-platform `@aigrep/*` binaries via the Nx release
   flow ported from aikill, falling back to `cargo install`), README with screenshots.

## Quality bar
- `cargo clippy -D warnings`, `cargo test` (parser, ranking, redaction, every adapter fixture).
- Snapshot tests of each screen at 132×40 with ratatui's `TestBackend`, compared visually against the
  prototype.
- No write ever lands in a harness store. The read-only guard test (see *Adapter contract*) runs every adapter
  against a read-only fixture copy and checks that nothing changed.
- Startup to interactive in under 150 ms with a warm index, and search under 50 ms on 5k sessions.

Start by reading the prototype and summarising its screens back to me. Then list your verified store
path, format and resume command for each of the 19 harnesses before writing adapter code, and flag any that
differ from the table above.