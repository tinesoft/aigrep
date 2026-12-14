# 09: What enter does

**What to build:** the "enter does" row in the Actions section, saved as `[actions] on_enter`, so `enter` is useful without the shell hook.
- **cd on exit** (the default) is today's behaviour.
- **copy path** copies the project path with the existing copy effect, keeps aig open, and shows a toast.
- **print path** exits and prints the project path on stdout, so `cd "$(aig)"` works without the hook.

See the [Settings spec](../spec.md), stories 57–60.

**Blocked by:** 02 (Settings screen with theme and accent).

**Status:** ready-for-agent

- [ ] The row writes `on_enter` (`cd`, `copy`, `print`).
- [ ] `cd`: `enter` does exactly what it does today, with and without the hook.
- [ ] `copy`: `enter` returns a copy effect for the project path and aig stays open with a toast.
- [ ] `print`: `enter` exits and the path is printed on stdout, with nothing else mixed into stdout.
- [ ] Harness tests on the returned effects (seam 2), and a binary test that print path writes the path to stdout (seam 3).
- [ ] The README and the v1 spec's exit-action decisions describe the setting.
