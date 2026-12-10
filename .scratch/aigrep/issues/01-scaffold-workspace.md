Type: task
Status: resolved

## Question

Scaffold the aigrep workspace by porting aikill's tooling (`tinesoft/aikill@develop`), so every
later ticket has somewhere to land. Specifically:

- Root files: `package.json` (pnpm, `prepare: husky`, the same scripts), `nx.json` (fixed release
  over `crates/*`, `defaultBase: develop`, tag `v{version}`, workspace `CHANGELOG.md`, GitHub
  release), `pnpm-workspace.yaml`, `Cargo.toml` workspace, `.cargo/config.toml`, `.editorconfig`,
  `.prettierrc`/`.prettierignore`, `.nxignore`, `.lintstagedrc.json`, `commitlint.config.mjs`,
  `.husky/{pre-commit,commit-msg}`, `patches/@monodon__rust@3.0.0.patch` (check it still applies),
  `LICENSE` (MIT).
- Crates: `crates/aigrep-core` (empty lib) and `crates/aigrep` (binary, clap `--version`/`--help`
  only). It must produce **two** binaries, `aigrep` and `aig`. Pick the cleanest way to do that
  (two `[[bin]]` targets on one `main`, or a symlink at packaging time) and record the choice.
- `.gitignore` additions. Keep the existing `.devcontainer/` but bring it in line with aikill's if
  it differs.
- Fix the source documents (map Notes): edit `docs/design/plan.md` to match the map's decisions.
  - Separate repo, not a shared monorepo; no `ai-adapters` shared with aikill.
  - Two crates instead of five.
  - Design paths are `docs/design/…`.
  - Names: `aigrep` + `aig` binaries, `@aigrep/*` scope.
  - Config in `~/.aigrep/`, index in the data dir.
  - The orphan modal offers `npx aikill`, not `--path`.
  - Make the matching copy change in `docs/design/Main.dc.html`'s orphan modal.

Done when `pnpm install && pnpm nx run-many -t build test lint` passes, a bad commit message is
rejected by the hook, and one conventional commit lands on `develop`.

## Answer

The workspace is scaffolded from `tinesoft/aikill@develop`. `pnpm install && pnpm nx run-many -t build test lint`
passes: 6 tasks over `aigrep-core` and `aigrep`.

**Ported as is (renamed aikill → aigrep):** `package.json` scripts, `nx.json` (fixed release over
`crates/*`, `defaultBase: develop`, tag `v{version}`, workspace `CHANGELOG.md`, GitHub release),
`pnpm-workspace.yaml`, `Cargo.toml` workspace (release profile: lto, strip, 1 codegen unit),
`.cargo/config.toml` (`target-dir = dist/target`), `.editorconfig`, `.prettierrc`, `.lintstagedrc.json`,
`commitlint.config.mjs`, `.husky/{pre-commit,commit-msg}`, `LICENSE` (MIT), and both crates' `project.json`.

**Two binaries: two `[[bin]]` targets, one shared `run()`.** `crates/aigrep` has a `lib.rs` with
`aigrep::run()`. `src/main.rs` (bin `aigrep`) and `src/bin/aig.rs` (bin `aig`) are the same three-line
`main`. I didn't use a packaging-time symlink, because then `cargo install aigrep` wouldn't give `aig`, and
symlinks are fragile on Windows and in npm tarballs. Two targets on the same `main.rs` would make cargo warn
about one file in several targets. clap takes the usage name from argv[0], so `aig --help` says
`Usage: aig`. `default-run = 'aigrep'`. The test `crates/aigrep/tests/cli.rs` checks `--version` and the
usage name for both binaries. **Pipeline consequence:** the build artifacts, MSI and npm shim must ship
both executables (see [CI and release pipeline](02-ci-release-pipeline.md)).

**Deliberate differences from aikill:**
- Nx 24: `nx` and `@nx/js` are both pinned to `24.1.1`, through `nx migrate`. Its only change was
  `affected.legacy: true` in `nx.json`. aikill is on Nx 23 and pins `@nx/js 23.0.0` against `nx ^23.0.0`,
  which installs two nx versions.
- The `@monodon/rust@3.0.0` patch still applies, and 3.0.0 is still the latest release. Both hunks were
  checked in `node_modules`.
- `.nxignore`/`.prettierignore` ignore `docs/` (aikill: `design/`). `.pnpm-store/` is gitignored and
  nx-ignored: pnpm creates it in the repo because `node_modules` is a separate devcontainer volume.
- `aigrep-core` has no dependencies yet. rusqlite and the rest arrive with their tickets.

**Devcontainer:** left as aigrep's own. None of aikill's devcontainer differences were ported (user's
call).

**Tagline:** "Search, read and resume past AI coding sessions across multiple AI harnesses" (package.json, Cargo.toml, README, `--help`, plan.md summary). The fixed "22" count stays only in the prototype UI copy.

**Source docs fixed:** `docs/design/plan.md` now has `docs/design/…` paths, a separate repo with copy-not-share
(ADR 0001), two crates, the `aigrep`/`aig` binaries, the `@aigrep/*` scope, `~/.aigrep/config.toml` + the
data-dir index + `AIGREP_HOME`, and `npx aikill` without `--path`. The orphan modal in
`docs/design/Main.dc.html` shows and copies `npx aikill`. Its subline now reads "scans every AI agent's
leftovers; this project shows up among the orphans".
