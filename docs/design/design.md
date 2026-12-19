# Design brief: "aigrep" — terminal UI for searching past AI coding sessions

## What to design
An interactive, high-fidelity **design prototype** of a terminal UI, plus a **logo sheet**. Design only;
implementation comes later. Render it as an emulated terminal: a **132×40 character grid**, monospace
(JetBrains Mono), every element aligned to character cells, keyboard-driven, with clickable rows.

## Style reference: match my "AIKill terminal UI" design
Open https://claude.ai/artifact/Janewhk3HQL16AbFwSqVhF. aigrep is its **sibling product**: same look and
feel, same chrome, same component vocabulary, its own identity. If you can't open the link, use this summary:

- **Chrome.**
  - Header row on `headerBg`: inline mark + product name + `›` + version + scan summary, and right-aligned
    `view n/N  View name   ◖ dark  ◆ accent`.
  - A context-sensitive key-hint row: `key` in accent bold + label in dim, separated by `  ·  `.
  - A status bar on `panel` with icon+value+label stats, a progress bar, and right-aligned info.
- **Borders and blocks.** Rounded borders `╭ ╮ ╰ ╯ ─ │`, with block titles inset as `┤ title ├` in accent
  bold. Column headers on `panelAlt`.
- **Selection.** Selected row gets a full-width `sel` background with `▌` in accent at the left. Section
  markers use `▍`.
- **Chips.** Agent chips are ` xxx ` in bold, with a per-agent fg on a per-agent bg.
- **Bars and misc.** Bars use `█`/`░`, meters `▰`/`▱`, spinner `⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏`. No emoji in the grid
  (double-width).
- **Modals.** Centered, over a backdrop dimmed by ~45%, with a `panel` fill and an accent border.
- **Lower band.** The default view ends with a band of three small blocks, including a
  "Same thing, headless" block showing equivalent CLI commands.
- **Tokens (dark / light).**
  bg #101013/#f4f1ea · panel #16161b/#fbf9f4 · panelAlt #1c1c23/#efece4 · fg #d7d7dc/#2c2a26 ·
  dim #8b8b95/#76726a · faint #5b5b65/#a8a397 · border #2c2c35/#ddd8cc · sel #23232e/#e8e3d6 ·
  selFg #f0f0f5/#1b1a17 · good #84d48f/#2f8a3f · warn #e3b673/#a9701a · bad #ef8c7d/#cb5341 ·
  info #7cc2e8/#2f76a8 · headerBg #0b0b0e/#ebe7dd
- **Accents.** teal #5fd6bf/#1c9685 (**aigrep default**), indigo #93a4ff/#5159d4, amber #e6b552/#b07414.
- **Toggles.** `t` toggles dark/light and `A` cycles accent.

## The product (for context)
`aigrep` indexes every AI coding session stored on the machine, across all harnesses. The user can:
- search the sessions
- jump to the related project folder (`enter` = cd into it on exit)
- resume the session in its original harness (`r`)
- open the folder in an editor (`e`) or in a new terminal pane (`w`)
- copy the path (`y`)

It is local-only, read-only, and redacts secrets in previews by default.

## Identity
- **Mark.** The AIKill bot face (`◉ ▲ ◉` with a `▁▁▁▁▁` mouth) inside a **magnifying lens with a handle**
  instead of a rifle scope. Box-drawing art, 4–5 lines.
- **Other pieces.** A compact single-width inline mark for the header, the wordmark `a i g r e p`
  (letter-spaced), and a horizontal lockup.
- **Tagline.** "search everything you ever asked your AI agents".

## Harness chips (19 harnesses; colour families by vendor + fixed 3-letter code)
Choose fg/bg pairs per family (shades within a family), readable in both themes. Every harness also shows a
support dot: `●` full, `◐` partial, `○` experimental.

| Family | Harnesses |
|---|---|
| Anthropic | Claude Code `cla` ● |
| OpenAI | Codex CLI `cdx` ● |
| Google | Antigravity `agy` ◐ |
| GitHub | Copilot CLI `cpc` ● · Copilot VS Code `cpv` ◐ |
| xAI | Grok Build `grk` ● |
| Mistral | Vibe `vib` ◐ |
| Editors | Cursor `cur` ◐ · Devin `dvn` ○ · Kiro `kir` ◐ · Zed `zed` ◐ |
| Open-source / other | opencode `opc` ● · Aider `aid` ◐ · Cline `cln` ◐ · Factory Droid `fdr` ○ · Qwen Code `qwn` ● · Kilo Code `kil` ● · goose `gse` ◐ · Continue `cnt` ◐ |

"Resume" is greyed out, with a reason, for sessions that can't resume (decided per session: some harnesses resume
only the sessions from their CLI store).

## Shared chrome content
- **Header.** `(mark) aigrep › npx @aigrep/cli   indexed 19 harnesses · 4,812 sessions · 0.04s`, right-aligned
  `1/4  Results   ◖ dark  ◆ teal`.
- **Query bar** (on every main view, under the header):
  - mode switch `literal · regex · fuzzy · semantic`; semantic is greyed out with the hint
    "enable with aigrep index --semantic" until enabled, then shows the Semantic model and, while
    catching up, Semantic coverage (`82% covered`) and `· partial` after the hit count
  - live hit count
  - syntax highlighting: facets in accent, values in fg, invalid tokens in bad
  - example query: `rate limit harness:cla,cdx role:user after:30d`
- **Status bar.** `⌕ 1,284 hits  ≣ 212 sessions  ◫ 37 projects  ◉ 14/19 harnesses`, an index freshness bar
  (with `semantic 82%` in warn while semantic search catches up), and right-aligned
  `read-only · redaction on`.
- **Role glyphs** (single-width): user `▸`, agent `◇`, tool `⚙`, shell command `$`, diff `±`, code `‹›`.

## Main layouts: 4 alternatives, switched with keys `1`–`4`
1. **Results (recommended default).**
   - A list grouped by harness:
     - **Group headers:** chip + name + support dot + hits + sessions
     - **Session sub-headers:** date, project path in info, git branch, hit count
     - **Hit rows:** role glyph, one-line snippet with the match in accent bold, time, right-aligned
       relevance bar
   - A detail strip showing ±3 messages around the selected hit.
   - A lower band of three blocks:
     - `By harness`: bars
     - `Index`: sessions, size, last update, watching
     - `Same thing, headless`: `npx @aigrep/cli "retry" --harness cla --json` · `npx @aigrep/cli --file src/auth.rs` · `npx @aigrep/mcp`
   - `g` cycles the grouping harness → project → day → none, and the block title shows the current one.
2. **Split.** Left: a facet sidebar with counts (harness, project, role, date buckets). Middle: the results.
   Right: a live transcript pane scrolled to the hit.
3. **Tree.** harness → project → session → hits. Right column:
   - `Project`: path, exists/orphaned, branch, last session, and the action keys `[enter] cd  [r] resume
     [e] editor  [o] pane`
   - `Saved & recent searches`
4. **Timeline.** Sessions by day across all harnesses. Each day row holds session blocks coloured by chip
   family, with the selected session's hits below.

## Other screens
- **Indexing splash** (first run, `ctrl-r` to replay): lens logo, wordmark, tagline, progress bar, and a
  streaming log of `✓`/`⏵` + chip + source path + session count. Footer: `esc start searching now`.
- **Sources (`S`):** a table of every harness with chip, name, support level, store path, sessions, size,
  last indexed and status. Undetected harnesses appear in faint as "not found"; one row shows an adapter
  warning.
- **Transcript reader (`v`/`space`):** full screen.
  - Header: chip, project, branch, model, date, duration
  - Role-glyph gutter; code blocks on panelAlt; tool calls collapsed to one line
  - Hits highlighted, with `n`/`N` hit navigation and an "hit 3/7" indicator
- **Modals:**
  - Resume confirm, showing the exact command (`claude --resume 8f2c…`) and working directory
  - Orphaned project (folder deleted), offering "clean up with aikill"
  - Export session to Markdown
  - Reveal redacted secret warning
  - First-run shell hook setup (`aigrep init zsh` snippet)
  - Help (`?`)
  - Quit (`q`)

## Interactions to wire up in the prototype
| Keys | Action |
|---|---|
| `/` | focus query |
| `tab` | match mode |
| `1`–`4` | layouts |
| `j/k` `↑/↓` | move |
| `h/l` | collapse/expand |
| `g` | grouping |
| `o` | sort (relevance → newest → oldest) |
| `f` | facets |
| `enter` | cd modal/toast |
| `r` | resume |
| `e` | editor |
| `w` | pane |
| `y` | copy path |
| `c` | copy code |
| `p` | copy prompt |
| `v` | transcript |
| `n/N` | next/previous hit |
| `x` | export |
| `S` | sources |
| `R` | reveal redacted |
| `t` / `A` | theme / accent |
| `:` / `` ` `` | command palette |
| `H` | start screen |
| `?` | help |
| `q` | quit |
| `esc` | back |

Mouse clicks select rows, chips, facets and stats. Key hints change with context.

## Mock data
Fictional but realistic:
- ~20 projects (`~/code/billing-api`, `~/code/infra-terraform`, `~/code/mobile-app`, …), one of them deleted
  to show the orphan state.
- The query "rate limit" returns hits across 8+ harnesses.
- At least one redacted secret (`sk-…████`), one `$` command hit and one `±` diff hit.

## Deliverables
1. The interactive prototype: all 4 layouts, the splash, sources, the transcript reader, all modals, both
   themes and the three accents.
2. A logo sheet: splash art, inline mark, wordmark, lockup, in both themes.

If something here conflicts with the AIKill reference, ask me before building.