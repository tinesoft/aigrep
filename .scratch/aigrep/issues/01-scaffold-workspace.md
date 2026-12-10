Type: task
Status: open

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
