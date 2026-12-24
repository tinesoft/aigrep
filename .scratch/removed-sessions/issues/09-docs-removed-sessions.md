# 09: Document removed sessions

**What to build:** user docs and plans no longer promise that the Index mirrors the stores.

**Blocked by:** 03, 04, 05, 06, 07, 08, 10

**Status:** resolved

- [x] README(s): `[index] removed`, `aigrep index --prune`, `--rebuild --yes`, the `removed:` facet
- [x] `crates/aigrep-mcp/README.md`: the `removed` field and the guarded-rebuild error
- [x] `docs/design/plan.md` (line 41, "The index mirrors the stores, so deletions follow") updated
- [x] Check the copy against the glossary's Avoid lists (no "orphan" for removed sessions)

## Comments

- README: a "Removed sessions" section (marks, `removed:`, the three ways to clean up, `[index] removed`, rebuilds,
  scripts and `--yes`), the facet, `--prune`, and `--semantic --yes` narrowed to the download.
- `crates/aigrep-mcp/README.md`: the `removed` field and input, and the `isError` result of a refused rebuild.
- `docs/design/plan.md`: the index no longer mirrors the stores; also the facet, the CLI flags, the marks, Sources, and
  the cleanup and launch modals. `design.md`, `CONTRIBUTING.md`, `GLOSSARY.md` and the other crates' READMEs needed nothing.
- Checked against the built binaries on a fake home: the flags, messages, exit codes, `removed = "delete"`, the export
  and the MCP error. The TUI copy was checked against the code and its snapshots.
- Found, not fixed: for one session the CLI's refusal reads "1 removed session … (their harness no longer keeps them)".
