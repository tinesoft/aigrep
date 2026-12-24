# Implementing tickets

For whoever builds a ticket, and for whoever delegates tickets to subagents. A delegating prompt points here and adds only what is particular to the ticket.

## The implementer

1. Start from the integration branch's tip: in a worktree, check that `HEAD` is that tip, and reset your branch onto it if not.
2. Read `CONTRIBUTING.md` ("Testing", "Reviewing"), `GLOSSARY.md`, the ticket, its spec and the ADRs they name, and the `## Comments` of the tickets it is blocked by.
3. Build it test-first, in the seams `CONTRIBUTING.md` lists. A departure from the spec changes the spec in the same commit.
4. UI copy and layout come from `docs/design/Main.dc.html`. When a state you need isn't there, report it, so it goes through `design.md` before the code.
5. Rebase onto the integration branch's tip, then run on that tree: `pnpm nx run-many -t test lint`, `cargo fmt --all -- --check` and `node tools/scripts/check-test-seams.mjs`.
6. In the ticket, tick the boxes you verified, set `Status: resolved`, and write under `## Comments`: names later tickets need, decisions, known limits. Commit it with the code.
7. Report the branch, the commits, the result of each check, and what you didn't verify.

## The per-ticket review

Each ticket gets a review of its own diff before it is merged, by an agent that didn't write it, against the spec and `CONTRIBUTING.md`, "Reviewing". Tickets it blocks start after that merge. This holds for a ticket that fixes review findings too, and comes on top of a final review of the whole branch: a wrong promise in a core ticket is otherwise built on by every ticket after it.

When a change can delete, overwrite or rebuild what a user can't get back, the reviewer also tries to lose data with throwaway tests in a scratch copy, on a fake home: stores that are unreadable, unlistable, partly read, moved or changed meanwhile; an earlier released Index format; a second process; the state changing between the question and the answer. The ticket merges once every loss found is fixed or accepted by the maintainer.

## Parallel tickets

Before starting tickets side by side, give each name, glyph or helper they share to one of them, or land it first in a commit of its own.
