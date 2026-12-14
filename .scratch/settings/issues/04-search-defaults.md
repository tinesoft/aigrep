# 04: Search defaults: mode, date range, sessions per group

**What to build:** the match mode, default date range and sessions per group rows, saved under `[search]`.
- A new run starts in the saved mode, and `tab` still cycles it for the current run only.
- The default range adds an `after:` facet to every query unless the query has its own `after:` or `before:`. It shows faintly in the query bar as a default, and the query text is never changed.
- Results groups show the saved number of sessions, and `l` loads that many more.
- The headless CLI applies the default range too.

See the [Settings spec](../spec.md): stories 33, 36–39 and 65.

**Blocked by:** 02 (Settings screen with theme and accent).

**Status:** ready-for-agent

- [ ] The rows write `mode`, `after` (`any`, `90d`, `30d`, `7d`) and `per_group` (3, 5, 10) under `[search]`.
- [ ] A saved range hides older sessions, a typed `after:`/`before:` overrides it, and the query bar shows the default faintly.
- [ ] Per group replaces the fixed count, both for the first view of a group and for `l`.
- [ ] Harness tests and snapshots for the query bar and grouped Results (seam 2). A core test that typed facets override the default range (seam 1). A binary test that a saved range changes headless results (seam 3).
- [ ] The v1 spec's story 91 lists the new keys.
