# Spec: Settings screen

Status: ready-for-agent

The Settings screen from the design artifact (`docs/design/Main.dc.html`: `settingsRows()`,
`drawSettings()`, the `⚙ s settings` footer button and the "Open Settings" palette command). The
prototype stays canonical for layout, glyphs, colours and copy, except where this spec says
otherwise. The [aigrep v1 spec](../aigrep/spec.md) wins over the design on any conflict. Vocabulary is
from [`GLOSSARY.md`](../../GLOSSARY.md).

## Problem Statement

Today a user can only change aig's behaviour by pressing a key that lasts one run (`g` grouping, `o`
sort, `tab` match mode), or by editing `~/.aigrep/config.toml` by hand, which only knows about the
theme, the accent, the editor, project roots and searches. There's no way to see what can be
configured. There's also no way to make a choice stick: a user who always wants the Split layout,
grouping by project, regex mode or the last 30 days has to set it up again on every launch. Some
choices have no switch at all, such as case sensitivity, whether subagent sessions show up, or
whether the live watcher runs.

## Solution

A Settings screen, opened with `s`, the footer's `⚙ s settings` button or the "Open Settings" palette
command. It lists every setting in five sections (Appearance, Search, Index, Privacy, Actions). The
user moves with `↑↓` and changes a value with `←→`, `enter` or `space`. Each change takes effect at once
and is saved to `~/.aigrep/config.toml` straight away. A right rail explains the selected setting and
shows the matching lines of the config file, so the user learns the file as they go and can edit it by
hand later. `esc` or `s` goes back to where the user came from.

## User Stories

### Opening and leaving

1. As a user, I want `s` to open Settings from any layout, the Reader or Sources, so that I can change
   a setting without losing my place.
2. As a user, I want `s` on the Start screen to open Settings while the search box is empty, and to
   type an `s` once I've started a query, so that searching for "s…" still works.
3. As a user, I want `s` typed into a focused query bar to stay a letter, so that the key never steals
   my typing.
4. As a mouse user, I want a `⚙ s settings` button in the footer next to `: commands` and `? help`,
   highlighted while Settings is open, so that I can find Settings without knowing the key.
5. As a palette user, I want an "Open Settings" command (key `s`) in the command palette, so that I can
   reach Settings by typing "set".
6. As a user, I want `esc` or `s` to leave Settings and return to the screen I opened it from, so that
   Settings is a detour, not a destination.
7. As a user, I want `/` in Settings to leave it and focus the query bar, so that I can search straight
   after changing a setting.
8. As a user, I want `1`–`4`, `S`, `H`, `?`, `:` and `q` to work from Settings as they do from any
   other screen, so that the global keys stay global.
9. As a user, I want the status bar to show `⚙ Settings` as the position while it's open, so that I
   know where I am.
10. As a user, I want `?` help to list `s settings`, so that every key is documented in one place.

### Moving and changing

11. As a keyboard user, I want `↑↓` or `j`/`k` to move between settings, skipping section headings,
    so that every stop is something I can change.
12. As a keyboard user, I want `→`, `l`, `enter` or `space` to step a setting to its next value, and
    `←` or `h` to its previous value, wrapping round, so that every choice is one key away.
13. As a user, I want on/off settings to read `[✓] on` or `[ ] off`, so that their state is obvious.
14. As a user, I want the selected row marked with `▸`, with `◂ value ▸` arrows around its value, so
    that I can see it can be changed sideways.
15. As a mouse user, I want a click on a row to select it and a click on the selected row to step its
    value, so that I can use Settings without the keyboard.
16. As a user, I want `t` and `A` to keep working in Settings and to update the theme and accent rows
    as I press them, so that the shortcuts and the screen agree.
17. As a user, I want the footer hints in Settings to read `↑↓ setting · ←→ change value · enter
    toggle · esc back · t theme · A accent`, so that I know the keys. (At 132 columns `A accent`
    doesn't fit before the footer buttons and is left out, as in the design.)

### Explaining and previewing

18. As a user, I want an "About this setting" box showing the selected setting's name, its current
    value and a sentence on what it does, so that I don't have to guess.
19. As a user, I want a `~/.aigrep/config.toml` box showing the file's lines, with the selected
    setting's line highlighted and kept in view, so that I learn which key in the file each row
    writes.
20. As a user, I want `▲`/`▼` marks when the file preview is scrolled, so that I know there is more.
21. As a user who set `AIGREP_HOME`, I want the preview's title to show the real config path, so that
    it never points me at a file aig isn't reading.

### Saving

22. As a user, I want every change saved to `config.toml` as soon as I make it, so that there is no
    "save" step to forget.
23. As a user who keeps comments and extra keys in `config.toml`, I want them kept when Settings saves,
    so that the screen never wipes what I wrote by hand.
24. As a user whose `config.toml` can't be read or written, I want a warning toast while the change
    still applies for this run, so that a broken file doesn't block me.
25. As a user, I want a setting I left at its default to stay out of the file, so that the file only
    holds what I chose.
26. As a user who edits `config.toml` by hand, I want an unknown or invalid value for one setting to
    fall back to that setting's default without discarding the rest of the file, so that one typo
    doesn't reset everything.

### Appearance

27. As a user, I want a **theme** setting (dark, light) that does the same as `t`, so that I can see
    and set it in one place.
28. As a user, I want an **accent** setting (teal, indigo, amber) that does the same as `A`, so that I
    can see and set it in one place.
29. As a user, I want an **open on** setting (start screen, last layout), so that aig can launch
    straight into the layout I last used, with my last search, when I give no query.
30. As a user, I want a **results layout** setting (results, split, tree, timeline) that picks the
    layout a search from the Start screen opens in, so that I land in the one I prefer. `1`–`4` still
    switch at any time.
31. As a user, I want a **group results by** setting (harness, project, day, none) that sets the
    grouping each run starts with, while `g` still changes it for the current run only.
32. As a user, I want a **sort sessions by** setting (relevance, newest, oldest) that sets the order
    each run starts with, while `o` still changes it for the current run only.

### Search

33. As a user, I want a **match mode** setting (literal, regex, fuzzy) that sets the mode each run
    starts in, while `tab` still cycles it for the current run only.
34. As a user, I want a **case** setting: smart (ignore case unless the query has a capital letter),
    ignore, or exact. Smart is the default, so that I can find `TODO` without also matching "todo".
35. As a user, I want case to apply to literal, regex and fuzzy modes alike, so that the setting means
    the same thing everywhere.
36. As a user, I want a **default date range** setting (any time, 90 days, 30 days, 7 days) that adds
    an `after:` facet to every query, so that old sessions stay out of the way.
37. As a user, I want an `after:` or `before:` I type to win over the default range, so that I can
    still search the past.
38. As a user, I want the default range to show in the query bar, faint and marked as a default, so
    that I know why old sessions are missing.
39. As a user, I want a **sessions per group** setting (3, 5, 10) for the Results layout, with `l`
    loading that many more, so that I can see more at once on a tall terminal.

### Index

40. As a user, I want a **watch stores live** on/off setting, so that I can turn off the file watcher
    on a slow disk or a network home. When it's off, aig rescans on every launch and `ctrl-r`, and the
    Index block says it isn't watching.
41. As a user, I want turning watch on or off to take effect at once, without a restart, so that I see
    the change.
42. As a user, I want an **include subagent sessions** on/off setting, so that I can hide sessions a
    harness started on its own. They stay indexed, and turning the setting back on shows them again
    without a rescan.
43. As a user, I want an **index location** setting (the platform data dir, the platform cache dir),
    so that I can keep the index out of backups.
44. As a user, I want a changed index location to take effect at the next launch, with a toast saying
    so, so that the index I'm using isn't swapped out from under me.
45. As a user with `AIGREP_HOME` set, I want the index location row to show that `AIGREP_HOME` decides
    it, and not let me change it, so that I'm not misled.
46. As a user, I want a **harness sources** row that opens the Sources screen, so that I can check
    which stores were found from Settings.

### Privacy

47. As a user, I want a **redact secrets in previews** on/off setting, shown in the warning colour
    when it's off, so that I can turn redaction off on purpose and see that it's off.
48. As a user, I want turning redaction off to ask for confirmation first, as `R` does, so that I
    don't expose my keys by accident on a shared screen.
49. As a user with redaction off, I want the status bar to show `redaction off` on every screen, so
    that I'm always reminded.
50. As a user, I want an **allow R to reveal** on/off setting. When it's off, `R` shows a toast saying
    reveal is off in Settings and reveals nothing, so that secrets can't be shown by a slip of the
    finger.
51. As a user, I want a **remember searches** on/off setting. When it's off, aig stops recording recent
    searches and hides the recent list on the Start screen, so that my queries aren't kept.
52. As a user, I want turning remember searches off to keep my saved searches, both the stored file
    and the `ctrl-s` list, so that only history is affected.

### Actions

53. As a user, I want an **editor (e)** setting (`$EDITOR`, code, zed, nvim, cursor) that writes the
    existing `editor` key, so that `e` opens projects in the editor I chose.
54. As a user whose `config.toml` names another editor, I want that value shown and kept in the cycle,
    so that Settings never loses my custom command.
55. As a user, I want a **new pane (w)** setting (auto, tmux, zellij, wezterm, windows terminal, off),
    so that I can choose where `w` and "resume in a new pane" open. Auto, the default, keeps today's
    detection order.
56. As a user who picks a multiplexer that isn't running, I want `w` to say it's unavailable, as it
    does today when none is found, so that the failure is clear.
57. As a user, I want an **enter does** setting (cd on exit, copy path, print path), so that I can use
    `enter` without the shell hook.
58. As a user with "copy path", I want `enter` to copy the project path and keep aig open with a
    toast, so that I can paste it anywhere.
59. As a user with "print path", I want `enter` to exit and print the project path on stdout, so that
    `cd "$(aig)"` works without the hook.
60. As a user with "cd on exit" and no shell hook, I want `enter` to behave as it does today, so that
    the default doesn't change.
61. As a user, I want a **shell hook** row showing "active", "in rc · restart shell" or "not
    installed", so that I know whether `enter` can cd.
62. As a user without an active hook, I want stepping the shell hook row to open the existing `aig
    init` modal, so that I can install it from Settings.
63. As a user with an active hook, I want stepping the row to show a "shell hook is active" toast, so
    that nothing happens by accident.

### Start-up

64. As a user, I want every saved default (layout, grouping, sort, mode, case, range, per group,
    watch, subagents, privacy, actions) applied on launch, so that aig starts the way I left it.
65. As a scripter, I want the headless CLI to follow case, the default date range and include subagent
    sessions, so that `aig <query>` agrees with the TUI, while `--json` output keeps its current fields.

## Implementation Decisions

### Config file

- The typed `Config` in the core grows the new settings. A missing key means the default, and a key
  left at its default isn't written. Saving keeps working as it does now: in place, keeping comments,
  unknown keys and layout, and refusing to write over a file it couldn't read.
- Existing keys stay where they are, so current files keep working: `editor` and `project_roots` at
  the top level, `theme` and `accent` under `[ui]`, `saved` and `recent`.
- New keys, by table (names follow the prototype's preview):
  - `[ui]`: `open_on` (`start`, `last`), `layout` (`results`, `split`, `tree`, `timeline`), `group_by`
    (`harness`, `project`, `day`, `none`), `sort` (`relevance`, `newest`, `oldest`).
  - `[search]`: `mode` (`literal`, `regex`, `fuzzy`), `case` (`smart`, `ignore`, `exact`), `after`
    (`any`, `90d`, `30d`, `7d`), `per_group` (3, 5, 10; 3 by default, the count Results showed before).
  - `[index]`: `watch` (bool), `subagents` (bool), `location` (`data`, `cache`).
  - `[privacy]`: `redact` (bool), `allow_reveal` (bool), `history` (bool).
  - `[actions]`: `pane` (`auto`, `tmux`, `zellij`, `wezterm`, `windows-terminal`, `off`), `on_enter`
    (`cd`, `copy`, `print`).
- Each setting reads on its own: an invalid value falls back to that setting's default instead of the
  whole file reading as defaults. Today a single bad value resets the whole file, and that stays true
  only for a file that isn't valid TOML at all.
- Saving leaves a key as the user wrote it while it still reads as the value being saved: a default
  written by hand stays, and so does a bad value until that setting is changed. A bad entry in
  `saved` or `recent` is skipped on reading; the other entries load.
- "Open on: last layout" needs the last layout and the last query. They come from the most recent
  entry in `recent` and the `layout` key, so nothing new is stored. With remember searches off,
  "last layout" opens that layout with no query.

### Settings model (the deep module)

- One table-driven settings model in the TUI's app layer. Each entry has a key, a section, a label, a
  description, its choices, how to read the current value from the App, and how to apply a new one.
  The screen, the key handling, the About box and the config preview are all driven from this one
  list, so adding a setting is one entry. Small interface: list rows, select, step ±1, and the preview
  lines.
- The preview lines are made from the same `Config` that is saved, set out the way the saver writes
  them. The preview never makes up keys of its own; the one exception is the design's
  `# editor = $VISUAL / $EDITOR` comment line, shown while `editor` is unset, which says where `e`
  looks instead.
- Settings is a new `Screen` beside Sources and the Reader, with its own selection state. It goes
  back to the previous screen as Sources does.
- `s` joins the global keys, with the same rules as `S` and `H`: not while the query is focused, and
  on Start only while the query is empty. "Open Settings" goes back into the palette (17 commands),
  and `⚙ s settings` goes back into the footer at the position the design gives it. The layout and
  commands buttons move left one step, and the button constants change to match.

### Behaviour behind each setting

- **Defaults applied at launch**: layout, grouping, sort and mode seed the App's run state. `g`, `o`
  and `tab` keep changing only the current run. Changing them in Settings changes both the default and
  the current run.
- **Case**: a case option travels with the match mode in the core's query input. Exact mode
  post-filters trigram candidates with a case-sensitive check. Fuzzy maps to the matcher's own
  smart/ignore/respect setting. Smart decides per term in literal mode (as nucleo does per atom), and
  over the pattern's literals in regex mode. Stepping the row re-runs the current query.
- **Default range**: the App adds the range when it runs a query, unless the query already has a
  typed `after:` or `before:`. The query text itself is never changed. The query bar shows the
  default faintly after the query, as `after:30d · default`. The Split layout's date facet counts
  ignore the default range, so they still show what a wider range would find. The headless CLI
  applies the same rule.
- **Per group**: replaces the fixed count used for the initial group size and for `l`.
- **Watch**: the indexer's watcher is started or stopped live. The Index block's `watching` line and
  the meter already reflect `Watching::Off`. Turning watch back on also rescans, to catch up on what
  the stores gained while it was off.
- **Subagents**: a query-time filter on session kind, in the core, so that both the TUI and the CLI
  get it. The index is unchanged.
- **Index location**: read once at start-up, when the index is opened. `AIGREP_HOME` still overrides
  it. A change saves, and shows the toast "index moves at next launch" when the new value differs
  from the location this launch uses (stepping back to it claims no move). The old index is left
  where it is.
- **Redact**: off is confirmed by the same modal `R` uses. It applies only where aig reads the
  original transcript (the Reader), because the index never stores secrets. The row's description
  says so; see Further Notes. The `redaction off` status flag already exists and is reused.
  Opened from Settings, the modal speaks of every secret in the Reader rather than one session's
  values. While redaction is off, `R` has nothing to reveal and says "redaction is off in Settings".
- **Allow reveal**: gates the existing `R` flow. While it's off, redaction can't be turned off
  either (the redact row shows the toast "reveal is off in Settings" and changes nothing), and the
  Reader never shows secrets, even when the file says `redact = false`.
- **History**: gates recording into `recent` and the Start screen's recent list. While it's off, the
  stored history isn't reused either: browsing or `enter` on an empty query runs the default query,
  and the Tree's searches box lists saved searches only.
- **Editor**: the existing `editor` key. "`$EDITOR`" means the key is unset. A custom value from the
  file is added to the cycle as an extra choice.
- **Pane**: `auto` keeps the current detection order. A named multiplexer is the only one tried. `off`
  disables `w` with the same toast as "no multiplexer". This is a new input to the pane-opening logic,
  inside the effects the App already returns.
- **Enter does**: `copy` returns the existing copy effect and stays open with a toast. `print` exits
  and prints the path on stdout as part of the exit summary path. `cd` is today's behaviour. So that
  `cd "$(aig)"` works, the TUI draws on the controlling terminal (`/dev/tty`, `CONOUT$` on Windows)
  when stdout isn't a terminal.
- **Shell hook row**: reads the existing hook state and opens the existing init modal. It isn't
  saved.

## Testing Decisions

A good test drives aig through an existing seam and checks what a user would see or what a script
would get: rendered frames, the `config.toml` on disk, returned effects, search results. Tests never
reach into the settings table or private App fields. No new seam is needed.

- **Seam 2, the TUI `App` through the test `Harness` at 132×40.** This is where most tests live.
  - An insta snapshot of the Settings screen with the defaults, and one at the bottom of the list
    with the preview scrolled.
  - Every way in and out: `s`, `esc`, the footer button, the palette command. Also `s` typed into a
    query, and `s` on Start before and after typing.
  - Moving and stepping with keys and clicks. Each change shows up in the frame and in the
    `config.toml` the Harness points at (it already exposes the path). Comments and unknown keys
    survive. An unwritable file gives the toast.
  - Launching with a prepared `Config` (the Harness already takes one): the saved layout, grouping,
    sort, mode and per-group count are what the first frame shows. "Open on: last layout" lands in
    the layout with the last query.
  - Behaviour through effects: `enter` with each "enter does" value, `w` with pane `off` or a named
    multiplexer, `R` with reveal off, turning redaction off asking for confirmation, history off not
    recording.
  - Footer: `⚙ s settings` is drawn and clickable, and highlighted while Settings is open. The palette
    snapshot moves to 17 commands.
- **Seam 1, the `aigrep-core` facade on fixtures**, for the parts that live in the core: case
  (smart, ignore, exact across the three modes), the subagent filter, typed facets beating the default
  range, and per-setting fallback when reading a config with one bad value.
- **Seam 3, the binary as a subprocess**: one test that a saved default range and `case = "exact"`
  change headless results.
- Prior art: `tests/palette.rs` and `tests/sources.rs` for a screen driven through the Harness, the
  config round-trip tests in the core's config module, and the query tests for modes and facets.

## Out of Scope

- Editing `project_roots` or saved searches in Settings. They stay hand-edited and `ctrl-s`.
- A free-text editor field. Custom editors are set in the file and then shown in the cycle.
- Moving or deleting the old index when the index location changes.
- Showing secrets in result previews when redaction is off. The index never holds them.
- Per-project or per-harness settings, and profiles.
- A settings CLI (`aig config …`).
- Hot-reloading `config.toml` when it's edited outside aig while aig runs.

## Further Notes

- **Design updated** (artifact version `1797221736-47fc`, synced to `docs/design/`): the config
  preview shows the real layout (`[ui]`, `editor` at the top level, `[index] location`,
  `[actions] pane` and `on_enter`). The index location choices are "data dir" and "cache dir". The new
  pane setting has `auto`. The redact and remember searches descriptions match this spec.
- **Design updated again** (artifact version `1797264880-4c4a`, synced to `docs/design/`): the query
  bar shows the default range faintly after the query (`after:30d · default`), on the layouts and on
  Start. The include subagent sessions description no longer says they aren't indexed.
- The v1 spec's story 91 and its Configuration decision should be extended to list the new keys when
  this lands, keeping the spec in step with the code.
- Suggested tracer bullets for `/to-tickets`:
  1. The Settings screen with theme and accent only. This covers the way in and out, the footer
     button, the palette command, the preview, and saving.
  2. The Appearance defaults (open on, layout, group, sort).
  3. Search (mode, case through the core, range, per group).
  4. Index (watch, subagents, location).
  5. Privacy.
  6. Actions (editor, pane, enter, hook row).

  Every ticket after the first depends only on the first.
