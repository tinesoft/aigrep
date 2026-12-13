# 25: Move the private test modules to the three seams

**What to build:** the 20 `#[cfg(test)]` modules under `crates/*/src` move to the seams in CONTRIBUTING.md's Testing section (core facade, TUI on `TestBackend`, real binaries), so each checks what a user or a script would see. A behaviour no seam can reach is either unreachable (delete the test) or a sign the seam is missing (say so in a comment here).

See the [aigrep v1 spec](../../aigrep/spec.md) and `tools/scripts/check-test-seams.mjs`.

**Blocked by:** none

**Status:** ready-for-agent

- [ ] Each file on `LEGACY` in `tools/scripts/check-test-seams.mjs` has its tests at a seam, and leaves the list as it's done (the check fails until it does)
- [ ] `LEGACY` is empty, and the script drops it
- [ ] `config.rs` first: `crates/aigrep-core/tests/config.rs` already covers saving, so its four private tests either move there or go

## Comments
