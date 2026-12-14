# 02: Settings screen with theme and accent

**What to build:** the Settings screen from the design, holding only the theme and accent rows (Appearance section). The user opens it with `s`, the footer's `⚙ s settings` button or the "Open Settings" palette command. They move and step values, see the About box and the `config.toml` preview, and every change is saved straight away. This builds the table-driven settings model that tickets 03–09 add rows to. See the [Settings spec](../spec.md): stories 1–28 and "Settings model".

**Blocked by:** 01 (Config reads each setting on its own).

**Status:** ready-for-agent

- [ ] `s` opens Settings from any layout, the Reader or Sources. On Start it opens Settings only while the query is empty, and it types an `s` into a focused query. `esc` or `s` returns to the previous screen, and `/` leaves Settings and focuses the query.
- [ ] Global keys (`1`–`4`, `S`, `H`, `?`, `:`, `q`, `t`, `A`) work from Settings. `t` and `A` update their rows as they're pressed.
- [ ] `↑↓`/`j k` move and skip section headings. `→`/`l`/`enter`/`space` step forward and `←`/`h` step back, wrapping round. Clicking a row selects it; clicking the selected row steps it.
- [ ] The selected row shows `▸` and `◂ value ▸`; on/off rows read `[✓] on` / `[ ] off`. The status bar position reads `⚙ Settings`. The footer hints match the design.
- [ ] The About box shows the label, the current value and the description. The config preview is built from the saved `Config` and shows the real path (respecting `AIGREP_HOME`). It highlights the selected setting's line, keeps it in view, and shows `▲`/`▼` when scrolled.
- [ ] Each change saves to `config.toml` at once, keeping comments and unknown keys. When it can't save, a warning toast appears and the change still applies for this run.
- [ ] The footer shows `⚙ s settings`, highlighted while Settings is open, with the layout and commands buttons moved one step left. The palette lists "Open Settings" (`s`), making 17 commands. `?` help lists `s settings`.
- [ ] insta snapshots of the Settings screen and the updated palette at 132×40. Harness tests cover every way in and out, stepping with keys and with clicks, and the file on disk after a change (seam 2).
- [ ] The README key table and the v1 spec (story 91, "Configuration and locations") mention Settings.
