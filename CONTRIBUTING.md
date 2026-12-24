# Contributing to aigrep

Thank you for your interest in contributing!

---

## Development setup

aigrep uses a **devcontainer** for a consistent, reproducible environment.

### Prerequisites

- [Docker](https://www.docker.com/)
- [VS Code](https://code.visualstudio.com/) with the
  [Dev Containers](https://marketplace.visualstudio.com/items?itemName=ms-vscode-remote.remote-containers)
  extension

### Getting started

1. Clone the repository:
    ```sh
    git clone https://github.com/tinesoft/aigrep.git
    cd aigrep
    ```
2. Open it in VS Code and click **Reopen in Container** when prompted (or run
   `Dev Containers: Reopen in Container` from the command palette).
3. The post-create script (`.devcontainer/post-create.sh`) installs the pnpm dependencies.
4. The container has Rust 1.96.0, Node 24 and pnpm. The crates themselves build with Rust 1.94
   or newer (`[workspace.package] rust-version` in the root `Cargo.toml`), which CI's "Minimum
   Rust version" job checks. Resolver 3 keeps `cargo update` on dependency versions that support
   it; to check locally, `cargo +1.94 check --workspace --all-targets`.

Without the devcontainer: install Rust (stable), Node 24 and pnpm 10, then run `pnpm install` once
so the git hooks work. `pnpm install` also sets `merge.ff` and `pull.ff` to `only`.

In a new Git worktree, run `pnpm install --prefer-offline` in the worktree first. Its `prepare` step
creates `.husky/_`, which git ignores: without it, git runs no hooks in the worktree (no commitlint,
no tests, no merge-commit guard) and says nothing. Give each worktree its own install rather than a
`node_modules` symlinked from another checkout. Worktrees that Claude Code creates get this from the
`WorktreeCreate` hook in `.claude/settings.json` (`tools/scripts/worktree-create.mjs`).

### Layout

| Path                      | What                                                                           |
| ------------------------- | ------------------------------------------------------------------------------ |
| `crates/aigrep-core`      | The library: adapters (one per harness), redaction, the SQLite index, queries  |
| `crates/aigrep`           | The `aigrep` binary: CLI, headless output, the ratatui TUI                     |
| `crates/aigrep-mcp`       | The `aigrep-mcp` binary: the MCP server                                        |
| `packages/aigrep`         | The npm shim `@aigrep/cli` (per-platform packages are built at release)        |
| `packages/mcp`            | The npm shim `@aigrep/mcp`, with the same launcher as `@aigrep/cli`            |
| `docs/design`             | The design: `Main.dc.html` (TUI prototype), `Logos.dc.html`, `plan.md`         |
| `docs/adr`, `GLOSSARY.md` | Decisions and the domain vocabulary (harness, store, session, hit, …)          |
| `assets`                  | Icons and README images (generated, see below)                                 |
| `tools/scripts`           | Release and Semantic model packaging, npm publish, media export, history check |

---

## Git workflow

This project follows a **develop-based git flow**:

| Branch        | Purpose                                         |
| ------------- | ----------------------------------------------- |
| `main`        | Release-ready code only. Never commit directly. |
| `develop`     | Integration branch. Feature branches land here. |
| `feat/<name>` | New features, branched from `develop`.          |
| `fix/<name>`  | Bug fixes, branched from `develop`.             |

```sh
git checkout develop
git pull
git checkout -b feat/my-feature

# ... make changes ...

git push -u origin feat/my-feature
# Open a PR targeting develop
```

History is linear: no merge commits, on any branch. Rebase your branch onto `develop`
(`git rebase develop`), then fast-forward `develop` to it (`git merge --ff-only`), or rebase-merge
the PR on GitHub. Fast-forward `main` to `develop` with `git push origin develop:main`, never a
merge commit, so `main` keeps the same commits `nx release` reads. Merge commits are refused
locally and checked in CI (`tools/scripts/check-linear.mjs`).

---

## Commit conventions

Commits follow [Conventional Commits](https://www.conventionalcommits.org/), enforced by
[commitlint](https://commitlint.js.org/) in a husky `commit-msg` hook. The `pre-commit` hook
formats staged files (rustfmt, prettier), runs the tests of the projects the staged files affect
(and of those that depend on them; CI runs them all) and refuses to
conclude a conflicted merge. The `pre-merge-commit` hook refuses merge commits. The `post-merge`,
`post-checkout` and `post-rewrite` hooks run `pnpm install --prefer-offline` when a merge, branch
checkout or rebase changes `pnpm-lock.yaml`.

```
<type>(<scope>): <short description>
```

| Type       | When to use                                               |
| ---------- | --------------------------------------------------------- |
| `feat`     | A new feature                                             |
| `fix`      | A bug fix                                                 |
| `chore`    | Build process, dependencies, tooling                      |
| `docs`     | Documentation only changes                                |
| `refactor` | Code restructuring without behavior change                |
| `test`     | Adding or fixing tests                                    |
| `ci`       | CI/CD configuration changes                               |
| `perf`     | A performance improvement                                 |
| `style`    | Formatting/whitespace changes with no code meaning change |
| `build`    | Changes to the build system or external dependencies      |
| `revert`   | Reverts a previous commit                                 |

```
feat(adapters): read Qwen Code checkpoints
fix(tui): keep the selection when the index refreshes
docs(readme): document the headless flags
```

Versions and the changelog come from these messages, so pick the type with care: `feat` bumps
the minor version, `fix` and `perf` the patch.

---

## Building

```sh
# Via Nx
pnpm nx build aigrep

# Via cargo
cargo build -p aigrep
cargo build --release -p aigrep    # dist/target/release/aigrep
```

---

## Testing

```sh
pnpm nx run-many -t test                                  # all crates
pnpm nx test aigrep --no-fail-fast                        # one crate, every failing test binary
pnpm nx test aigrep --test=tui --args=start_screen        # one test file, filtered by name
pnpm nx test mcp-npm                                      # the npm launchers (vitest)
pnpm nx inspect mcp-npm                                   # the MCP Inspector UI on a release aigrep-mcp
node --test 'tools/scripts/**/*.test.mjs'                 # the Node scripts in tools/scripts
```

`pnpm nx inspect mcp-npm` serves your real `~/.aigrep`. `pnpm smoke:npm` packs the npm packages,
installs them in a temp project and runs `npx @aigrep/cli` and `npx @aigrep/mcp`.

Run tests and lint through Nx rather than plain `cargo`. Nx builds each crate in its own
`dist/target/<crate>` and caches the result; plain `cargo` builds in `dist/target/debug`, so the
next Nx run (the pre-commit hook included) compiles everything again.

If a build ends with `ld terminated with signal 9`, the machine ran out of memory: lower
`CARGO_BUILD_JOBS` (the devcontainer sets 5) and pass `--parallel=1` to Nx, as the pre-commit hook does.

Tests drive aigrep through one of four seams and check what a user or a script would see. They
never assert on private functions or SQL. CI enforces the seams: `tools/scripts/check-test-seams.mjs`
fails on a `#[cfg(test)]` module under `crates/*/src`.

1. **The `aigrep-core` facade, on a fake home** (`crates/aigrep-core/tests`). Each harness has a
   fixture tree under `tests/fixtures/<code>/home`, copying the real store layout. SQLite stores
   are kept as `.sql` dumps and built when the fixture is copied. Fixtures never hold real
   secrets: the planted ones only match the redaction rules.
2. **The TUI, drawn with ratatui's `TestBackend`** (`crates/aigrep/tests`, harness in
   `tests/common/mod.rs`). A fixed clock (2026-12-10 12:00 UTC), a 132×40 terminal and the
   fixtures. Screens are compared as text snapshots in `tests/snapshots`.
3. **The real binaries as subprocesses** (`crates/aigrep/tests/cli.rs`), with `HOME` and
   `AIGREP_HOME` pointing at temporary copies of the fixtures.
4. **The MCP server in process** (`crates/aigrep-mcp/tests`, test rig in `tests/common/mod.rs`).
   A `Server` on a temporary copy of the core fixtures, driven by an `rmcp` client over an
   in-memory duplex, with a clock the test moves by hand. Each result's `structuredContent` is
   checked against the tool's `outputSchema`.

Snapshots use [insta](https://insta.rs). A changed screen writes a `.snap.new` next to the
snapshot. Read the diff of each, then accept them with `cargo insta accept`
(`--snapshot <name>.snap` for one), or one at a time in a terminal with `cargo insta review`. The
devcontainer installs `cargo-insta`.

Point `AIGREP_HOME` at an empty folder when you run aigrep by hand, so your real index and config
stay untouched:

```sh
AIGREP_HOME=$(mktemp -d) cargo run -p aigrep --bin aigrep
```

That run still reads your real sessions. Changing `HOME` is not enough to keep them out: adapters
also read store variables such as `CLAUDE_CONFIG_DIR` (set in the devcontainer), `CODEX_HOME` and
`XDG_DATA_HOME`. To run on an empty machine, as the tests do, clear the environment and run the
built binary (cargo itself needs the variables `env -i` drops):

```sh
cargo build -p aigrep && T=$(mktemp -d) && mkdir "$T/home" &&
  env -i PATH="$PATH" TERM="$TERM" HOME="$T/home" AIGREP_HOME="$T/aigrep" dist/target/debug/aigrep
```

---

## Linting

```sh
pnpm nx run-many -t lint      # clippy on every target, tests included, -D warnings
cargo fmt --all -- --check    # format check
```

---

## Reviewing

Review each ticket's change before it is merged (`docs/agents/implementing.md`), leaving out
fixtures, snapshots and the tracker:

```sh
git diff <base>...HEAD -- . ':!**/tests/fixtures/**' ':!**/tests/snapshots/**' ':!.scratch/**'
```

A change that departs from the spec (`.scratch/<feature>/spec.md`) updates the spec in the same
commit. A trade-off a later contributor might undo, such as a cap that keeps a performance
budget, also gets an ADR in `docs/adr/`.

Names, comments, docs and user-facing text use the terms in `GLOSSARY.md`, in its meaning. Check
each new name and sentence against the _Avoid_ line of the term it means: "agent" is only the
Role, never the AI coding tool or the MCP host; a type is named after a domain term only when it
models that term (a test rig is not a `Harness`).

---

## Adding a harness

1. Read how the harness stores its sessions, and write the findings down first, with sources
   (see `.scratch/aigrep/research/harness-store-*.md` for the format).
2. Add an adapter in `crates/aigrep-core/src/adapters/`: its `AdapterInfo` (3-letter code, name,
   family, support level, stores and resume command), `discover` (the store files) and `read`
   (sessions and messages). Register it in the `REGISTRY` slice of `adapters/mod.rs`.
3. Add a fixture home under `crates/aigrep-core/tests/fixtures/<code>/home` with every store
   generation the adapter reads, and snapshot tests in `tests/adapters.rs`.
4. Add the harness to the supported harnesses table of the README.

An adapter only reads: it never writes to, locks or migrates a harness's store. SQLite stores
are read from a snapshot copy.

---

## Design

The TUI is built against the design prototype in `docs/design/Main.dc.html` (every screen,
glyph, colour, key and piece of copy). It is a copy of a design artifact: a UI change goes into
the design first, and the copy is synced once the maintainer confirms it. Where the design and
the spec disagree, the spec wins. See [`docs/agents/design.md`](docs/agents/design.md).

### Icons and README media

The app icons and the README images are generated and committed. Regenerate them with:

```sh
# The logo sheet (docs/design/Logos.dc.html) → assets/icons/* (PNG, .ico, .icns),
# crates/aigrep/wix/icon.ico (exe and MSI icon) and the README header images.
node tools/scripts/export-icons.mjs

# The screenshots and the demo GIF, drawn by the real TUI on the test fixtures
# (crates/aigrep/tests/readme_media.rs). Needs ImageMagick (`magick`) for the GIF, and the JetBrains Mono font.
node tools/scripts/render-media.mjs
```

`crates/aigrep/tests/release_assets.rs` checks that the icons, the bundle metadata and every
image the README links to are in place.

---

## Release process

Releases are cut by CI with [Nx Release](https://nx.dev/features/manage-releases) from the
conventional commits:

```sh
pnpm release:dry    # preview the next version and changelog locally
```

The crates and the npm packages (`packages/aigrep`, `packages/mcp`) share one version. A `fix` or `feat` commit
releases only when it touches one of them: a change to `tools/scripts` or the workflows alone ships
with the next release, not on its own.

Fast-forwarding `main` to `develop` with `pnpm release:promote` runs
`.github/workflows/release.yml`. The script pushes only when CI passed on that exact `develop` commit
(`--dry-run` checks without pushing). The workflow tests the tree, bumps the
version, writes `CHANGELOG.md`, tags `v<version>`, cross-compiles both binaries for every platform,
attests them, uploads them (archives and the Windows MSI) to the GitHub Release, and publishes the
crates to crates.io (`aigrep-core` first) and the packages to npm (one per platform, carrying both
binaries, as `optionalDependencies` of `@aigrep/cli` and `@aigrep/mcp`, so `npx @aigrep/cli` and
`npx @aigrep/mcp` need no separate install). The Windows MSI installs the CLI only.

Then it brings the release commit and tag back to `develop` without a merge commit: `develop` is
fast-forwarded to `main`, or, when `develop` has moved on since, a `chore/back-merge-main` PR is
opened to rebase-merge.

The very first release (1.0.0) only runs by hand: **Actions → Release → Run workflow** with
`first_release` ticked. See `tools/scripts/check-release.sh`.

### Semantic model assets

The Semantic models aren't released with aigrep: they live under their own GitHub release tag,
`semantic-models-v1`, so a model isn't uploaded again with every aigrep release (ADR 0004).
`crates/aigrep-core/semantic-models.json` pins each model's Hugging Face revision and source sha256 and
records the asset aigrep downloads. To rebuild the assets:

```sh
node tools/scripts/semantic-models.mjs --out <dir>          # check: same bytes as the manifest
node tools/scripts/semantic-models.mjs --out <dir> --write  # record new sizes and sha256
```

The script downloads the pinned files (about 560 MB), checks the licence in each README at that
revision, converts the weights to f16 and packs one tar per model with `config.json`,
`tokenizer.json`, `aigrep-model.json`, `LICENSE` and `NOTICE`. The output is byte-for-byte
reproducible. `aigrep index --semantic --semantic-model <dir>/aigrep-semantic-english-v1.tar`
uses a tar without uploading it. Moving to a new model or revision means a new generation tag
(`semantic-models-v2`), so the files already published never change.

To publish a generation, create its release and then check which release GitHub calls latest:
`gh release create semantic-models-v2 --latest=false …` can still mark it latest. `install.sh`
picks the newest `v*` tag, so installs are safe. If `gh api repos/tinesoft/aigrep/releases/latest
-q .tag_name` doesn't print the current aigrep tag, run `gh release edit <that tag> --latest`.
