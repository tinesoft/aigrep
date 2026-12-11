# 09: cd on exit and the shell hook

**What to build:** `enter` on a hit moves the user's shell into the session's project when aig quits, through the `aig()` shell wrapper; users without the hook are offered it once, and users outside it get the path copied.

See the [aigrep v1 spec](../../aigrep/spec.md).

**Blocked by:** 06

**Status:** ready-for-agent

- [ ] The App returns side effects as values; a thin executor in the binary performs them (smoke-tested only)
- [ ] `aig init <zsh|bash|fish|pwsh>` prints the wrapper; another shell exits non-zero with the supported list
- [ ] The wrapper exports `AIGREP_CD_FILE`; aig writes the path only when it is set; the hook is active exactly when it is set
- [ ] Hook modal with shell tabs (first: `$SHELL`, always pwsh on Windows), the exact rc file per shell and OS, `eval` line when `aig` is on `PATH`, static block otherwise
- [ ] Append only once: no write if the marker or any `aig init`/`aigrep init` line is present; never rewrite or remove
- [ ] The three `enter` toasts from the plan (pending cd, added to rc, didn't start through the hook)
- [ ] Exit summary on stdout when it is a TTY, and the Quit modal variants
- [ ] TUI tests assert the returned effects; binary tests cover `init`
