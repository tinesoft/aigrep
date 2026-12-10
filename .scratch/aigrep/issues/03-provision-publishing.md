Type: task
Status: open
Blocked by: 02

## Question

Human checklist (HITL), so a real release can publish:

- Create the npm `@aigrep` scope (user scope or org, whichever aikill's amended npm packaging
  decision used for `@aikill`), and confirm the unscoped `aigrep` name is still free.
- Create an npm automation/granular token and store it as the repo secret that
  [CI/release pipeline port](02-ci-release-pipeline.md) names.
- Claim `aigrep` on crates.io (publish a placeholder or reserve it), create a crates.io token, and
  store it as a secret.
- Check repo settings on `tinesoft/aigrep`: Actions permissions, `develop`/`main` branches, branch
  protection, and attestations.

Resolved when every secret and variable the pipeline lists exists. Record where each one lives,
never its value.
