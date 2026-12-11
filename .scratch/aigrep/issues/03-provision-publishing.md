Type: task
Status: closed
Blocked by: 02

## Question

Human checklist (HITL), so a real release can publish:

- Create the npm `@aigrep` scope (user scope or org, whichever aikill's amended npm packaging
  decision used for `@aikill`), and confirm the unscoped `aigrep` name is still free.
- Create an npm granular token that can publish `aigrep` and `@aigrep/*`, and store it as the repo
  secret `NPM_TOKEN` (the name used in [CI/release pipeline port](02-ci-release-pipeline.md)). npm write
  tokens now expire, so decide whether to rotate the token or switch the npm job to trusted publishing
  (OIDC).
- Claim `aigrep` and `aigrep-core` on crates.io (publish a placeholder or reserve them), create a
  crates.io token with the publish-new scope, and store it as the repo secret `CARGO_REGISTRY_TOKEN`.
- Check repo settings on `tinesoft/aigrep`: Actions permissions, `develop`/`main` branches, branch
  protection (the `version` job pushes the release commit and tag to `main` as `github-actions[bot]`), and
  attestations (they need a public repo). No Nx Cloud token is needed.

Resolved when every secret and variable the pipeline lists exists. Record where each one lives,
never its value.

## Comments

**2026-12-10: decisions and checks (the wizard is still to be run).**

State found: `tinesoft/aigrep` is **public** (so attestations work) but **empty**: no branches, no secrets,
no rulesets or branch protection. Actions: all actions allowed, default workflow token `read`. That's fine,
because `release.yml` grants `contents: write` per job. `aigrep` (npm), `aigrep` and `aigrep-core`
(crates.io) are all still unpublished. As with aikill, `@aigrep` needs an npm **Organization**, since the
scope doesn't come with the `tinesoft` account (aikill's npm packaging ticket, Amendment 2).

Facts that drove the decisions (docs.npmjs.com/about-access-tokens and /trusted-publishers, crates.io RFC 3691):
classic npm tokens are gone since 2025-11. **Publishing with a granular token ends in January 2027.**
npm trusted publishing needs npm ≥ 11.5.1, `id-token: write`, a `repository.url` that matches the repo,
one config per package, and in practice a package that already exists. crates.io trusted publishing
also needs a first publish done with a token.

Decided with the user:
- **npm: bootstrap + OIDC, no `NPM_TOKEN`.** Publish `0.0.0` placeholders of all 6 packages from a local
  login, then add a GitHub Actions trusted publisher to each (`tinesoft` / `aigrep` / `release.yml`,
  no environment). Pipeline changed to match: the `npm-publish` job gets `permissions: {contents: read,
  id-token: write}`, an `npm install -g npm@^11.5.1` step, and no `NODE_AUTH_TOKEN`. `npm-publish.mjs`
  now gives the platform packages a `repository` field (OIDC rejects them without it). **Renaming
  `release.yml` breaks npm publishing** until all 6 trusted publishers are updated.
- **crates.io: an API token** `CARGO_REGISTRY_TOKEN` (publish-new + publish-update, crates `aigrep*`, with an
  expiry). The pipeline is unchanged, and the first CI release claims both crate names. Trusted publishing can
  follow later, once the crates exist.
- **Branches: the user pushes `develop` and `main` themselves.**

**2026-12-11: npm switched to the tinesoft/watchdog pattern (user's request).** This replaces the placeholder
plan above. `NPM_TOKEN` is used **only for the first publish**, and the first CI release creates the 6
packages. After that, add a trusted publisher to each package (`tinesoft` / `aigrep` / `release.yml`), then
**delete the `NPM_TOKEN` secret**. npm picks OIDC on its own once a package has it set up. The `npm-publish` job
keeps `id-token: write` and passes `NODE_AUTH_TOKEN: secrets.NPM_TOKEN`. There is no npm upgrade step.
`npm-publish.mjs` publishes with `--provenance --access public`. Token: granular, bypass 2FA, read-write on
all packages (`aigrep` doesn't exist yet, so it can't be picked by name), 30 days. **1.0.0 must ship before
January 2027**, when npm stops token publishing.

Checklist: [`.scratch/aigrep/scripts/provision-publishing.sh`](../scripts/provision-publishing.sh) (run from
the repo root). Stages: npm org → `NPM_TOKEN` → crates.io token → `CARGO_REGISTRY_TOKEN` → push branches. Its closing
summary lists the follow-up after the first release (trusted publishers, delete `NPM_TOKEN`).

**2026-12-11: wizard stages 1–5 done (user).** Checked with `gh secret list -R tinesoft/aigrep`:

- npm Organization `aigrep` created on npmjs.com (owner `tinesoft`).
- `NPM_TOKEN`: GitHub Actions repo secret on `tinesoft/aigrep`. Granular npm token `aigrep-first-publish` on
  the `tinesoft` npm account, 30 days, so it expires around 2027-01-09. For the first publish only.
- `CARGO_REGISTRY_TOKEN`: GitHub Actions repo secret on `tinesoft/aigrep`. crates.io token `aigrep-ci-publish`
  on the `tinesoft` crates.io account (publish-new + publish-update, crates `aigrep*`), **expires 2037-12-10**.
- No local copies: neither token is written to `.env`.

**Still open:** stage 6, pushing `develop` and `main` to `origin` (the remote has no branches yet). The wizard
displayed "5 stages" because `TOTAL_STAGES` was wrong; fixed to 6. Resolve this ticket once both branches are
pushed and the first `release.yml` run on `main` is green (or a no-op).

**Follow-up after the first npm release** (not part of resolving this ticket): add a GitHub Actions trusted
publisher (`tinesoft` / `aigrep` / `release.yml`, no environment) to each of the 6 packages, then
`gh secret delete NPM_TOKEN` and revoke the token on npmjs.com.

**2026-12-11: branches pushed, accidental 1.0.0 undone.** Pushing `main` for the first time ran `release.yml`,
whose first-release path always cuts `1.0.0`: it tagged `v1.0.0`, pushed a release commit to `main` and created a
GitHub Release of the empty scaffold. Nothing was published, because both macOS builds failed (`macos-14` is no
longer a supported runner). The Release and tag were deleted and `main` force-reset to `develop`. The release run
that the force-push started was cancelled before its version job.

Fixed on `develop`: the macOS builds use `macos-latest`, and CI's `cross-build` job builds both macOS targets, so
a retired runner fails in CI. The first release now only runs from a manual `workflow_dispatch` of `release.yml`
with `first_release` ticked. Before a `v*` tag exists, a push to `main` tests and stops.

## Answer

**2026-12-11: resolved.** Every secret the pipeline reads exists, and both branches are on `origin`.

| What | Where | Expires |
| --- | --- | --- |
| npm Organization `aigrep` (scope `@aigrep`) | npmjs.com, owner `tinesoft` | n/a |
| `NPM_TOKEN` (granular `aigrep-first-publish`, first publish only) | GitHub Actions repo secret, `tinesoft/aigrep` | ~2027-01-09 |
| `CARGO_REGISTRY_TOKEN` (`aigrep-ci-publish`, publish-new + publish-update, `aigrep*`) | GitHub Actions repo secret, `tinesoft/aigrep` | 2037-12-10 |
| `develop`, `main` | `origin`, both at `3608981` | n/a |

The guard was checked on `main`: Release run 48698908412 tested, printed "Skipping", and created no tag or release.

**First release:** Actions → Release → Run workflow on `main` with `first_release` ticked, before `NPM_TOKEN`
expires (~2027-01-09; npm also ends token publishing in January 2027). **After it:** add a trusted publisher to
each of the 6 npm packages (`tinesoft` / `aigrep` / `release.yml`, no environment), then delete `NPM_TOKEN` and
revoke it. The same guard and runner fix went to aikill as PR tinesoft/aikill#2.
