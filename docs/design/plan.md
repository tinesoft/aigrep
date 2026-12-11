# Task: implement `aigrep` (aig) — a Rust + ratatui TUI to search past AI coding sessions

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
- `enter`: cd into the session's project folder when aig exits
- `r`: resume the session in its own harness
- open the folder in `$EDITOR` or a new tmux/zellij pane

It is **read-only** (never writes to harness stores), **local-only** (no network), and **redacts secrets** in
all output by default.

## Architecture (Rust workspace in its own Nx repo, two crates)
- **`aigrep-core`** (library, no UI):
  - **Model and adapters:** one adapter per harness. It discovers stores and parses them into the model,
    and knows support level, resume command and the reason resume is unavailable.
  - **Index:** SQLite + FTS5 (via `rusqlite`, bundled).
    - FTS5 `trigram` table with external content on redacted `messages`. Hit ranges are computed in Rust
      for each match mode.
    - Incremental: re-parse only store files whose (mtime, size) changed, and rewrite only the sessions
      whose hash changed. The index mirrors the stores, so deletions follow.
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
  - It builds **two binaries**, `aigrep` and the short alias `aig`, as two `[[bin]]` targets that both call
    `aigrep::run()`.

Names and locations:
- `aigrep` on crates.io and npm. Per-platform npm packages live under the `@aigrep/*` scope.
- Config: `~/.aigrep/config.toml` (theme, accent, project roots, saved searches). Index: the platform data
  dir. `AIGREP_HOME` overrides both (tests, fixtures).

Streaming: the TUI must be usable while indexing runs. Results include whatever is already indexed, and the
splash can be skipped with `esc`.

## Data model
```rust
enum HarnessId { Cla, Cdx, Gem, Agy, Cpc, Cpv, Grk, Vib, Cur, Wsf, Kir, Zed, Opc, Aid, Cln, Roo, Amp, Fdr, Qwn, Kil, Gse, Cnt }
enum Support { Full, Partial, Experimental }        // ● good / ◐ warn / ○ dim
enum Role { User, Agent, Tool, Shell, Diff, Code }  // ▸ accent-bold / ◇ info / ⚙ dim / $ good / ± warn / ‹› dim
struct Session {
    id: String, harness: HarnessId, project: PathBuf, project_exists: bool,
    branch: Option<String>, model: Option<String>, started: DateTime<Local>, duration: Duration,
    messages: Vec<Message>, source_path: PathBuf,
}
struct Message {
    idx: u32, role: Role, ts: DateTime<Local>, text: String,
    code: Option<(String /*lang*/, Vec<String>)>, diff_lines: Vec<String>,
    shell_output: Vec<String>, files_touched: Vec<PathBuf>,
}
struct Hit { session_id: String, msg_idx: u32, ranges: Vec<Range<usize>>, score: f32 }
struct AdapterInfo {
    id: HarnessId, name: &'static str, family: Family, support: Support,
    store_globs: Vec<String>, resume: Option<&'static str /* "{id}" template */>,
    no_resume_why: Option<&'static str>,
}
```
`Family`: Anthropic, OpenAI, Google, GitHub, xAI, Mistral, Editors, Open-source/other.
Orphan = `!project_exists`.

## Adapters (22, all in the MVP)
For each adapter: verify the real store path(s) and format on macOS, Linux and Windows/WSL; parse
defensively; mark unknown schema versions with an adapter warning (shown in Sources) instead of failing.
Add fixture-based unit tests per adapter.

| code | harness | family | support | resume (verify!) |
|---|---|---|---|---|
| cla | Claude Code | anthropic | full | `claude --resume {id}` |
| cdx | Codex CLI | openai | full | `codex resume {id}` |
| gem | Gemini CLI (legacy) | google | full | verify |
| agy | Antigravity | google | experimental | none: "reopens in the app only". Its store is protobuf `.pb`, believed to be under `~/.gemini/antigravity/` (the mock path is wrong) |
| cpc | Copilot CLI | github | full | verify |
| cpv | Copilot VS Code | github | partial | none: "no resume command in VS Code" (VS Code `workspaceStorage`) |
| grk | Grok Build | xai | full | verify (`~/.grok`) |
| vib | Mistral Vibe | mistral | full | verify (`~/.vibe`, or `VIBE_HOME`) |
| cur | Cursor | editors | partial | none: "reopens in the editor only" (SQLite `state.vscdb`) |
| wsf | Windsurf | editors | partial | none: "Cascade has no CLI resume" |
| kir | Kiro | editors | partial | none: "reopens in the IDE only" |
| zed | Zed | editors | experimental | none |
| opc | opencode | oss | full | verify |
| aid | Aider | oss | partial | `aider --restore-chat-history` (from `**/.aider.chat.history.md` under roots) |
| cln | Cline | oss | partial | none: "reopen from the task history panel" |
| roo | Roo | oss | partial | none, same reason |
| amp | Amp | oss | experimental | verify |
| fdr | Factory Droid | oss | experimental | verify |
| qwn | Qwen Code | oss | experimental | none: "no resume flag yet" |
| kil | Kilo Code | oss | experimental | none: "reopen from the task history panel" |
| gse | goose | oss | experimental | verify |
| cnt | Continue | oss | experimental | none |

- Session discovery covers standard home locations, OS editor storage, project-local folders under
  configurable roots, and WSL on Windows.
- **Read SQLite stores from a snapshot copy** (`db` + `-wal` + `-shm` copied into a temp dir under the data
  dir), so running editors are never locked or modified. `immutable=1` can read torn pages, and `mode=ro` can
  create a `-shm` file next to the store.

## Query language
- Free text, `"exact phrase"`, `-term`.
- Facets `key:v1,v2`, negated with `-key:`. Keys: `harness`, `role`, `after`, `before`, `project`,
  `branch`, `model`.
  - `harness` takes codes (`cla,cdx`).
  - `role` takes `user|agent|tool|shell|diff|code`.
  - `after`/`before` take durations (`7d`, `30d`, `90d`) or ISO dates.
- Match modes (`tab` cycles): `literal → regex → fuzzy`. `semantic` is shown but disabled; clicking it shows
  the toast "semantic search is off · enable with aig index --semantic" (a v1.1 feature).
- Highlighting in the query bar:
  - facet keys: accent bold
  - valid values: fg
  - invalid values or tokens: bad
  - free text: fg, or info in regex mode
- An invalid regex shows `error` in the hit count and a `bad` inset on the query box.

## Screens (see the matching `draw*` in the prototype)
**Screen grid:** header row 0 · query box rows 2–6 · content rows 8–35 · key hints row 37 · status row 39.
Side margins are 3 columns.

**Shared chrome**
- **Header** (`drawHeader`), on `headerBg`:
  - inline mark `(◉)╲`, with parens faint, `◉` accent bold, `╲` dim
  - `aigrep` in accent bold, then `›`, then `npx aigrep@1.0`
  - index summary, faint
  - right side: `<n>/4  <View>` (or `⌕ Search` / `◫ Sources` / `≣ Transcript`) + `◖ dark`/`◗ light` +
    `◆ <accent>`; theme and accent are clickable
  - **Omit** the prototype's "` screens" jump picker: it is a review tool, not a feature.
- **Query box** (`drawQuery`): 5 rows, titled `search` or `search · typing`.
  - `⌕` prompt and the highlighted query.
  - Mode switch `literal · regex · fuzzy · semantic` (the active mode on `sel`), then `│`, then `<n> hits`.
  - Bottom-border insets:
    - left, focused: `enter run · tab mode · ctrl-u clear · esc leave`
    - left, unfocused: `/ to type · facets: …`
    - right: `semantic off · enable with aig index --semantic`
  - The block cursor blinks.
- **Key hint row** (`drawHints`): context-sensitive.
  - Disabled actions are drawn faint with the reason, e.g. `r resume (reopens in the editor only)`.
  - On an orphaned result, `enter` shows `(folder deleted)`.
  - `? help` is right-aligned.
- **Status bar** (`drawStatus`): `⌕ hits · ≣ sessions · ◫ projects · ◉ n/22 harnesses`, then
  `index ████ 97% · 2m ago`, and right-aligned `read-only · redaction on` (redaction state in warn when
  revealed).
  - Each stat is clickable: hits → Results, sessions → Timeline, projects → Tree, harnesses → Sources.
- **Toast** (`drawToast`): 3-row box at the bottom right (row 32), icon `✓` good / `⚠` warn / `›` info,
  auto-dismiss after ~2.6 s.

**0. Start screen** (`drawHome`): shown when there is no query.
- Lens art, wordmark `a i g r e p`, tagline.
- A 108×7 search box titled `search <N> sessions · <n> harnesses`, with the modes on its bottom border.
- A facet cheat line.
- Three suggestion columns: `▍ try`, `▍ saved` (★ warn), `▍ recent` (◷ + relative time), each entry
  syntax-highlighted.
- `or browse everything  1 results  2 split  3 tree  4 timeline  i sources`.
- Keys: `↑↓` picks a suggestion, `enter` searches (empty query → last/default query), and with an empty
  query `1–4`/`i`/`?` act directly.
- `esc` on an empty query in any layout returns here.

**1. Results** (`drawResults`, default layout)
- Main box (content height − 8), titled `Results · grouped by <g> · <sort>`, with the inset
  `g group · s sort`.
- Column header on `panelAlt`: `harness › session › hit`, `time`, `relevance`. The active sort column is in
  accent.
- Rows:
  - **Group:** `▾/▸` + chip + name bold + support dot + family (faint), with right-aligned
    `N hits · M sessions`. The chip is clickable and toggles a `harness:` facet.
  - **Session:** `▾/▸` + date time (dim) + project (info, or bad if orphaned) + `⎇ branch`, with
    right-aligned short id or `✗ folder deleted` + hit count.
  - **Hit:** role glyph + one-line snippet, match in accent bold + time + 8-cell `▰▱` relevance meter.
  - **More:** `… N more sessions   l load 5 more`. Default: 3 sessions per group.
- Accent scrollbar on the right border. Empty, no-hit and regex-error states are in the prototype.
- **Detail strip** below a hairline: `▍ context ±3 · chip · project · id · msg i/n`, right-aligned
  `v open transcript`, then 7 message rows (time, glyph, text). The selected message is on `sel`; tool
  calls are faint and end in `▸`.
- **Lower band**, three blocks:
  - `By harness`: top 5 chips with bars in the chip colour, and `+N more harnesses`
  - `Index`: sessions, on disk, updated, watching (spinner, good), semantic (faint)
  - `Same thing, headless`: `$ aig "rate limit" --harness cla --json`, `$ aig --file src/auth.rs`,
    `$ aig mcp`, with explanations
- Grouping `g`: harness → project → day → none. Sort `s`: relevance → newest → oldest.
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

**Sources** (`i`, `drawSources`)
- A 22-row table: chip, name, support (dot + word), store (info), sessions, size, indexed, status
  (`✓ ok`, `⠹ indexing`, `⚠ adapter`, `not found` faint). Not-found rows are entirely faint, with dimmed
  chips.
- Detail block for the selected row: family + support, store, `reads` (what this support level extracts),
  resume command or reason, and status or warning text.
- `enter` reindexes that harness.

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
- `indexing X of Y sessions · n of 22 harnesses`.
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
| **Resume** | 84×14 | chip/name/date/messages; `command` on panelAlt (`$` good); `in` path `● exists`; branch; "runs in: this terminal · aig exits first"; read-only note | `[enter] resume [o] in a new pane [c] copy command [esc]` |
| **Orphan** | 84×17 | gone path in bad; last seen; sessions stay searchable; cd/editor/pane are off; `▍ clean up with aikill` + `$ npx aikill` (aikill has no path filter) | `[a] copy aikill command [r] resume in ~ [y] copy path [esc]` |
| **Export to Markdown** | 84×17 | session, target file `~/Downloads/<date> <project> <harness> <id>.md`; options: include tool calls, include shell output, keep secrets redacted (when off: warn + "⚠ secrets will be written in clear text"), bold every hit, YAML front matter; preview | `↑↓ space enter esc` |
| **Reveal secret** | 84×14, warn border | which message holds it; `VAR=sk-…████████`; scrollback warning; redaction returns when you leave the session | `enter esc` |
| **Shell hook setup** | 86×17 | shell tabs zsh/bash/fish (+ pwsh in the real app); rc file comment; the line (`eval "$(aig init zsh)"` / `aig init fish \| source`); what it does; "without it: y still copies the path" | `[enter] append to <rc> [c] copy [tab] shell [esc] not now` |
| **Help** | 104×26 | two columns of groups: Search, Move, Read / Act on a hit, Look; copy them from the prototype | `esc` |
| **Quit** | 56×8 | "Nothing was changed — aig is read-only." plus `on exit cd <path>` when a cd is pending | `[q] quit [esc] stay` |

## Actions and behaviour
- **`enter` (cd).**
  - If the project is orphaned, open the orphan modal.
  - If the hook isn't installed, open the shell-hook modal first.
  - Otherwise store a pending cd and toast `on exit your shell will cd <path> · q to quit now`.
  - On exit, aig writes the path to the temp file the `aig()` wrapper reads, and the wrapper runs `cd`.
    `aig init <shell>` prints that wrapper.
  - After quitting, print a one-line summary to stdout: `aigrep · N hits in M sessions · read-only, nothing
    changed`.
- **`r` (resume).** Orphaned → orphan modal. No resume support → warn toast with the reason. Otherwise the
  resume modal. On confirm: restore the terminal, `chdir` to the project, and `exec` the harness command
  (`o` runs it in a new tmux/zellij pane instead).
- **`e`** opens `$EDITOR`/`$VISUAL` on the folder. **`o`** opens a new tmux/zellij pane in it.
- **Copy actions** go through the clipboard (arboard, falling back to OSC 52):
  - `y` copies the path
  - `c` copies the nearest code block or diff after the hit
  - `p` copies the nearest preceding user prompt
- **`x`** opens the export modal. **`R`** toggles reveal (modal first; any toggle shows a toast).
- **Global keys:** `/` focus query · `tab` mode · `ctrl-u` clear · `1–4` layouts · `i` sources ·
  `v`/`space` reader · `f` facets (jumps to Split) · `g` group · `s` sort · `t` theme · `T` accent
  (teal → indigo → amber) · `?` help · `q` quit · `ctrl-r` splash/reindex · `esc` back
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
  Copy all 22 pairs exactly. Chips for not-found harnesses are blended 55% toward the background.
- **Glyphs:**
  - borders `╭╮╰╯─│`, titles `┤ title ├`
  - selection `▌`, sections `▍`, fold `▾/▸`
  - bars `█░`, meters `▰▱`
  - spinner `⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏`
  - branch `⎇`
  - stats `⌕ ≣ ◫ ◉`
  - No emoji anywhere.

## Headless CLI (same index, no TUI)
- `aig "<query>" [--harness cla,cdx] [--role user] [--after 30d] [--project p] [--json] [--limit N]`
  prints grouped plain text, or JSON lines when `--json` is given.
- `aig --file <path>` lists sessions that touched a file.
- `aig init <zsh|bash|fish|pwsh>` prints the shell hook.
- `aig index [--rebuild] [--semantic]`: `--semantic` prints "coming in v1.1" for now.
- `aig sources [--json]`.
- `aig mcp`: **v1.1**. Stub the subcommand with a clear message.

## Milestones (deliver and demo each before moving on)
1. Workspace, model, SQLite index, query parser + tests; adapters for cla, cdx, opc, plus a fixture corpus.
2. TUI chrome, Start, Results, Reader, toasts, help/quit modals, themes/accents, mouse.
3. Actions: cd hook + `init`, resume, editor, pane, copy, export, redaction + reveal, orphan → aikill.
4. Split, Tree, Timeline, Sources, Splash, watch mode, incremental indexing.
5. All remaining adapters (full → partial → experimental), each with fixtures and a Sources status.
6. Headless CLI, `npx aigrep` packaging (prebuilt per-platform `@aigrep/*` binaries via the Nx release
   flow ported from aikill, falling back to `cargo install`), README with screenshots.

## Quality bar
- `cargo clippy -D warnings`, `cargo test` (parser, ranking, redaction, every adapter fixture).
- Snapshot tests of each screen at 132×40 with ratatui's `TestBackend`, compared visually against the
  prototype.
- No write ever lands in a harness store. Add a test that runs every adapter against a read-only fixture
  copy.
- Startup to interactive in under 150 ms with a warm index, and search under 50 ms on 5k sessions.

Start by reading the prototype and summarising its screens back to me. Then list your verified store
path, format and resume command for each of the 22 harnesses before writing adapter code, and flag any that
differ from the table above.