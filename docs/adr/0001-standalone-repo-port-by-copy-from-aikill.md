# Standalone repo, code ported from aikill by copy

aigrep lives in its own repo (`tinesoft/aigrep`) with the same tooling as aikill: pnpm + Nx +
`@monodon/rust`, husky/commitlint/lint-staged, and ported `ci.yml`/`release.yml`. It is **not** a
crate in a shared monorepo with aikill, even though the original `docs/design/plan.md` assumed
that. Where aikill already has something useful (store-path knowledge, theme tokens, chrome,
hit-testing, scrollbars, modals), aigrep **copies and adapts** it. It does not depend on a shared
crate.

## Considered options

- **Shared crates on crates.io** (`ai-adapters`, a UI kit) used by both products. Rejected for now.
  aikill's adapters find leftover *paths* to size and delete, and aigrep's adapters must *parse
  transcripts* and know resume commands, so they share little. aikill's UI pieces also sit inside
  its binary crate. Pulling them out would mean refactoring aikill and changing its release in the
  middle of this effort.
- **Git dependency on the aikill repo.** Rejected: it couples the two release cycles and doesn't
  work with crates.io publishing.

## Consequences

The copies will drift apart. If the two products later need to stay in step, pulling out shared
crates is a separate effort and starts with a new ADR.
