# 11: Fix what the code review found

**What to build:** no path drops a session, or marks it removed, unless its harness really no longer keeps it, or the user confirmed. Found by the review of `751e07a...b04f920`; 1–6 were reproduced with throwaway tests.

See the [spec](../spec.md), "What counts as removed", "Cleanup" and "Rebuilds".

**Blocked by:** 03–10

**Status:** ready-for-agent

Losing sessions:

- [ ] 1. A store file read only in part (`UnknownSchema` or `ParseErrors` on some sessions; `read_failed` in `index.rs`) leaves the sessions it didn't emit as they are, under `delete` too. Zed reproduced; check Goose, Devin and every other multi-session store
- [ ] 2. A folder that can't be listed (`read_dir` error, e.g. `chmod 311`) isn't "no files": its sessions stay as they are. Today they're treated as excluded by a setting and deleted, even under `keep`
- [ ] 3. `index --rebuild` always rescans before it counts, not only when nothing is marked removed
- [ ] 4. A store file that was unreadable when it came back is tried again at every rescan, also when it held only removed sessions, or none after a cleanup
- [ ] 5. The guard on a format change also covers a session cut from a store file that still exists (the file changed since the last rescan, and no store emits the session), and sessions of a store file that can't be read now
- [ ] 6. Switching to `delete` in Settings counts and asks for vanished sessions that no rescan has marked yet (`choose_removed` in `app/cleanup.rs`), and what is dropped is what was asked, or is reported
- [ ] 7. Between the answer and the rebuild, sessions that vanished meanwhile aren't dropped uncounted
- [ ] The spec and ADR 0007 sentences that allowed 3 and 5 (added in tickets 04 and 10) are taken back
- [ ] The rebuild export uses the most complete options the existing export has, tool messages included

Smaller:

- [ ] After a damaged Index is rebuilt, the splash doesn't say "index format changed"
- [ ] The export at launch shows its progress instead of freezing the screen
- [ ] On a removed session, the footer keeps the hints after resume and reveal (`esc back` included) at 132 columns: the reason goes when it doesn't fit; the toast and reader header still give it
- [ ] `aigrep sources` shows the removed count, also for a harness whose stores are all gone
- [ ] CLI prompt and refusal: right singular ("its harness no longer keeps it")
- [ ] README: a facet-only query lists no hits on the command line, so scripts need search text too
- [ ] `crates/aigrep-mcp/src/failure.rs`: "agent" isn't used for the AI tool
- [ ] `+N more` in the cleanup modal has a test
- [ ] `no_network::the_tui_runs_with_networking_denied` no longer flakes (cause found, not a longer sleep)
- [ ] Clean-ups: a rescan-context struct for `upkeep`, `summary` and `touched` in `index.rs`; facet keys and their values defined together; one `index.db` path helper; a clearer name than `Stake` beside `AtStake`

## Comments
