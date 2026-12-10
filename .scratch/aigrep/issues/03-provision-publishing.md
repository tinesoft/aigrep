Type: task
Status: open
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
