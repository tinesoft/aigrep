# 03: Appearance defaults

**What to build:** the open on, results layout, group results by and sort sessions by rows. They are saved under `[ui]` and applied when aig launches, so it starts the way the user left it. `g` and `o` still change only the current run; changing a row changes both the default and the current run. See the [Settings spec](../spec.md), stories 29–32 and 64.

**Blocked by:** 02 (Settings screen with theme and accent).

**Status:** ready-for-agent

- [ ] Each row steps through its choices and writes `open_on`, `layout`, `group_by` or `sort` under `[ui]`.
- [ ] With a saved layout, a search from Start opens in that layout. A saved grouping and sort are what the first frame shows.
- [ ] Open on "last layout" launches into the saved layout with the most recent search. With remember searches off (ticket 07) or no recent search, it opens that layout with no query.
- [ ] Pressing `g` or `o` doesn't change the saved file.
- [ ] Harness tests launch with a prepared `Config` and check the first frame (seam 2). The v1 spec's story 91 lists the new keys.
