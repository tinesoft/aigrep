Type: task
Status: open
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
