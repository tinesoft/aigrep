Type: task
Status: resolved
Blocked by: 01

## Question

Port aikill's `.github/workflows/ci.yml` and `release.yml`, plus `tools/scripts/build-artifacts.sh`,
`check-release.sh`, `npm-publish.mjs` and the `packages/aigrep/` npm shim, to aigrep. Rename
aikill → aigrep throughout, and use `@aigrep/*` platform packages that ship both `aigrep` and `aig`
bins.

The steps: CI on `develop`; release on `main` running test → `nx release` version → 5-target build
matrix + MSI (`cargo-wix`) → attest → GitHub Release upload → crates.io + npm publish in parallel.

Check what differs from aikill and decide each:
- rusqlite `bundled` (C compile) under `cross` for aarch64 linux, and on Windows msvc
- the second binary name in the archives, the MSI and the npm shim
- any aikill-specific secret or variable names

Also write `install.sh`. List the secrets and variables the pipeline expects; they feed
[Provision publishing](03-provision-publishing.md).

## Answer

Ported from `tinesoft/aikill@develop` (8869151) and renamed aikill → aigrep: `.github/workflows/{ci,release}.yml`,
`tools/scripts/{build-artifacts.sh,check-release.sh,npm-publish.mjs}`, `packages/aigrep/` (npm shim),
`crates/aigrep/wix/{main.wxs,License.rtf}` and `install.sh`. The pipeline is unchanged: CI on `develop`
(check/test/clippy, fmt, commitlint on PRs). Release on `main` runs test → `check-release.sh` (`nx release`,
first release pinned to 1.0.0) → 5-target matrix + MSI (`cargo-wix@0.3.9`) → sha256sums + build provenance
attestation → `gh release upload`. Then crates.io (`nx release publish`) and npm run in parallel.

**Verified locally:** `build-artifacts.sh` packs `aigrep` + `aig` + LICENSE. `npm-publish.mjs`, run with
`npm publish` stubbed to `npm pack`, builds all 6 packages with the right versions and `optionalDependencies`.
Installing the packed main + linux-arm64 tarballs gives working `aigrep` and `aig` bins. `aig --help` says
`Usage: aig`, and exit codes pass through. `install.sh`, run with `curl` stubbed to serve local artifacts,
fetches the latest release, verifies the checksum and installs both bins. `nx release 1.0.0 --first-release
--dry-run` bumps both crates. `nx run-many -t build test lint fmt` passes. Not run: cross/MSVC/macOS builds
and the MSI (no Docker or Windows here), and the real publish (blocked on
[Provision publishing](03-provision-publishing.md)).

**Decisions on what differs from aikill:**
- **rusqlite `bundled` (and zstd) C builds: no pipeline change.** `cc` uses the target gcc from cross 0.2.5's
  aarch64 image (it sets `CC_<target>`), and on `windows-latest` it finds MSVC `cl.exe` through vswhere.
  macOS uses clang. aikill has no C dependencies, though, so this is untested. aigrep's release builds only
  after the version job has pushed a tag, so a C build failure would leave a tag with no assets. To catch it
  early, **`ci.yml` gains a `cross-build` job** that builds `aarch64-unknown-linux-gnu` (cross) and
  `x86_64-pc-windows-msvc` on every `develop` push and PR.
- **Second binary: shipped everywhere.** The archives stage `aigrep` and `aig` (`.exe` on Windows). The MSI
  has a second component, `aig.exe`, in the same `bin` dir that goes on PATH. Each `@aigrep/*` platform
  package ships both binaries. The main `aigrep` npm package has two bins (`bin/aigrep.js`, `bin/aig.js`),
  both thin wrappers over `lib/launch.js`, and each launches the binary with its own name so clap prints the
  right usage. `install.sh` installs both. Cost: the platform packages are twice the size (~2× the binary).
  We accept that rather than relying on `spawnSync`'s `argv0`, which Windows ignores.
- **Secrets: Nx Cloud dropped.** aikill injects `NX_CLOUD_ACCESS_TOKEN`, but aigrep has no Nx Cloud workspace
  (`nx.json` has no `nxCloudId`). So all three lines are removed and the pipeline needs one secret fewer.
  The other secret names are kept as in aikill (`NPM_TOKEN`, `CARGO_REGISTRY_TOKEN`).
- **MSI:** new `UpgradeCode` (`4BC06B3D-995B-4921-B574-9500A9DE7A12`) and a new PATH component GUID. They must
  never change between releases. `ARPHELPLINK` points to the repo. **No product icon:** aigrep has no
  `.ico` asset, so the MSI `Icon`/`ARPPRODUCTICON` pair is commented out, and there is no `build.rs`/`winres`
  exe icon and no `[package.metadata.bundle]`. This is in the map's fog.

**Fixed along the way:**
- **Bug inherited from aikill:** `npm-publish.mjs` called `mkdtempSync(tmpdir()/@scope/name-)`. The scope's
  `/` makes mkdtemp look for a missing `@aigrep/` dir, so the npm job crashed (ENOENT) on its first platform
  package. The fix flattens `@`/`/` in the prefix. **aikill has the same bug.**
- `nx release version` rewrites `Cargo.toml` and **drops TOML comments**. The two-binaries comment moved from
  `crates/aigrep/Cargo.toml` to the doc comment in `src/bin/aig.rs`.

**What the pipeline expects** (input to [Provision publishing](03-provision-publishing.md)):

| Name | Kind | Used by | Notes |
|---|---|---|---|
| `NPM_TOKEN` | repo secret | release.yml `npm-publish` (as `NODE_AUTH_TOKEN`) | must publish `aigrep` and every `@aigrep/*` package |
| `CARGO_REGISTRY_TOKEN` | repo secret | release.yml `publish` | must publish new crates `aigrep-core` and `aigrep` (both still free on 2026-12-10) |
| `GITHUB_TOKEN` | automatic | `version` (push commit + tag, GitHub Release), `upload` | the workflow requests `contents: write`. `main` must accept pushes from `github-actions[bot]` |
| `id-token` / `attestations: write` | job permissions | `upload` | `attest-build-provenance` needs a **public** repo (or GHEC) |

No repository variables. `ci.yml` uses no secrets.
