# 12: Bring the copy added while building into the design artifact

**What to build:** the design artifact shows what tickets 05, 06, 07 and 11 added beyond the confirmed design, so the maintainer can confirm it: steps 1–3 of `docs/agents/design.md`, "Changing the design first", then `Status: ready-for-human`. The code is already built, so the design follows it; where the maintainer changes something, the code follows the design.

**Blocked by:** 05, 06, 07, 11

**Status:** resolved

- [x] Everything in the copy table of ticket 11's Comments, and the additions listed in the Comments of 05, 06 and 07, shown or reachable in the prototype
- [x] A gallery entry for the damaged-Index launch modal and for the export progress
- [x] Script checked with `node --check`; published; version noted below
- [x] Confirmed by the maintainer in the artifact
- [x] Synced to `docs/design/`, `artifact-version` updated

## Comments

### Version `1798066971-aaae` (over `1798060452-3502`), only `project/Main.dc.html`

The live file was identical to `docs/design/Main.dc.html` before this change: no edits of the maintainer's to keep.

Open https://claude.ai/artifact/5wr7Lfg5tWtgYBmcumiodt, click the terminal, `esc` (leaves the search box), `` ` `` for the
palette, type the words in the first column, `enter`. `t` switches the theme outside modals.

| Type | Shows |
| --- | --- |
| `store can't` | Launch modal with sessions in a store that can't be read: title, second line, `unread` row, "each session". `enter` twice exports, `r` rebuilds: their titles and toasts say "sessions" |
| `index damaged` | Damaged Index: `r` rebuild or `q` quit. `r` goes on to the splash and the toast `index rebuilt` |
| `export progress` | `writing · 52 of 128 files`, held still; only `ctrl-c` (or its button) works. Running: `export folder`, then `enter` |
| `splash after` | `index was damaged · rebuilding`, held still. `r` in "Launch · index format changed" shows `index format changed · rebuilding` |
| `clean up one` | Cleanup of one session (`Its harness…`, `keep it`, footer too), and `removed stays "delete" · …` |
| `more harnesses` | `+7 more` in the cleanup modal |
| `couldn't count` | Settings toast |
| `couldn't drop` | Cleanup toast |
| `store gone` | Sources: a `not found` harness that keeps its session count and a `removed` line |
| `truncated` | Reader: `… truncated` without `R reveals full`; `R` gives the "can't reveal the full text" toast |

Also changed, to follow the code:

- Footer on a removed session: the reason goes when it doesn't fit, `esc back` stays ("Removed session · transcript").
- Reader header: long fields are cut so `⊘ removed` never runs into `hit 1/2`.
- After a rebuild at launch the splash goes to the start screen, no longer to the results.
- `ctrl-c` quits every launch modal; a long export error takes a second line.
- Sample data: Factory Droid has 3 removed sessions, Cursor 4 instead of 7 (totals unchanged); `cla` 6d25e7a9 has a
  truncated message.

**Left out**

- Command-line only, not a TUI screen: the `aigrep sources`, question and refusal, and `index --prune` rows of ticket 11's table.
- Only on terminals narrower than the prototype's 132 columns: Split's title without `· live`, the Start screen's shorter
  facet line, the Sources count dropped from the title bar.
- The reasons kept in the footer: they need more than 132 columns.
- Not in the tickets' lists, seen in the code: the export errors `can't read the index · nothing dropped · <why>` and
  `nothing dropped · <why>`.

**For the maintainer to rule on**

1. The damaged-Index modal's copy, and that `enter` does nothing there (`r` rebuilds).
2. `fix that first to keep them`: the modal doesn't say which store, or how.
3. At 132 columns the reader's footer on a removed session shows neither `R reveal` nor `r resume`: `esc back` takes the
   room, and `p copy prompt` and `x export` go too. The keys still work.
4. The start screen, not the results, after a rebuild at launch.
5. `To keep one, open it and press x to export it first.` stays as it is when there is only one session.
6. Errors show the core's prefix: `… · index: database is locked`.

**Verified:** `node --check`; every gallery state drawn in both themes; the launch modals and the `+N more` line compared
with the code's snapshots (only sample values differ, plus the cleanup modal's Settings/Sources variant); scripted key
presses through the flows; the page in headless Chromium with the artifact's current runtime (1280×800, 132×40 cells): the
ten new states looked at in dark and light, the export, damaged and quit flows in dark, no page errors. The live file's
hash equals the tested one.
**Not verified:** the page opened on claude.ai itself (needs the owner's sign-in).

- 2026-12-24: the maintainer confirmed the design in the artifact. Synced from version `1798077746-d5ee`, whose `Main.dc.html` is the file published as `1798066971-aaae`. Points 1 and 4 stay as designed; points 2 and 3 change in ticket 14; 5 and 6 stay.
