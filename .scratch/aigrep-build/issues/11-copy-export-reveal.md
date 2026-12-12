# 11: Copy, export and reveal

**What to build:** The user can copy a hit's path, nearest code block or nearest prompt; export a session to Markdown; and deliberately reveal a redacted secret.

See the [aigrep v1 spec](../../aigrep/spec.md).

**Blocked by:** 02, 07

**Status:** resolved

- [x] `y`, `c`, `p` copy through arboard, with OSC 52 over SSH, with no display, always on Linux, and as a fallback; `copied · via terminal` toast for OSC 52-only
- [x] Export modal with its options and preview; the file name pattern from the plan; turning redaction off shows the warning
- [x] Reveal modal; reveal and unredacted export re-read the session from its store (snapshotting SQLite again); "source gone · can't reveal" when it's missing
- [x] Redaction returns when the user leaves the session; the status bar shows the revealed state in warn
- [x] Tests for the effects, the export content, and reveal against fixtures
