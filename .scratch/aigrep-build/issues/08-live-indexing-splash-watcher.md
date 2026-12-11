# 08: Live indexing: splash, streaming and watcher

**What to build:** The TUI stays usable while indexing: the first run shows the splash with progress per harness and store, `esc` skips to searching, results fill in as batches commit, later runs open instantly and rescan in the background, and sessions created while aig runs appear on their own.

See the [aigrep v1 spec](../../aigrep/spec.md).

**Blocked by:** 03, 06

**Status:** ready-for-agent

- [ ] The TUI opens the existing index immediately and rescans in the background
- [ ] Splash as in the prototype (progress bar, counts, streaming log, `esc start searching now`), shown on first run, on rebuild ("index format changed · rebuilding") and on `ctrl-r`
- [ ] The status bar's index meter and freshness follow `IndexProgress`
- [ ] The TUI re-runs the current query on each commit, debounced ~100 ms, through its own read connection
- [ ] A `notify` watcher on each store root, debounced ~500 ms; if a watch fails, polling the rescan keys every 30 s
- [ ] Snapshot tests of the splash; a test that a session added to a fixture during a run appears
