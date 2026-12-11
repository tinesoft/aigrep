# 01: Headless search across Claude Code sessions (tracer bullet)

**What to build:** Running `aig "rate limit"` with `AIGREP_HOME` and a fake `HOME` pointing at a Claude Code fixture prints the matching sessions and hits as grouped plain text. This is the thinnest path through every layer: an injected `Env`, the static adapter registry with one adapter (Claude Code), the session model, a SQLite + FTS5 `trigram` index built from scratch, literal matching, and the `aigrep-core` facade that the binary calls. Later tickets widen each layer.

See the [aigrep v1 spec](../../aigrep/spec.md).

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] The core facade opens an index on an `Env`, rescans it, and runs a literal query, returning grouped results with hit ranges
- [ ] The Claude Code adapter reads a fixture tree under a fake home that copies the real layout (JSONL under the projects folder, project taken from each line's `cwd`, `api-request-blob` records skipped, subagent transcripts as subagent sessions in the parent's project)
- [ ] Each message has exactly one role; mixed records are split in order
- [ ] The index lives under `AIGREP_HOME` (or the platform data dir) and never inside a harness folder
- [ ] An `insta` snapshot of the adapter's parsed sessions, and a core test of a literal search over the fixture
- [ ] A binary test (extending the existing one) runs `aig "<text>"` against the fixture and checks the plain-text output
- [ ] The model types match the plan's *Data model* (harness ids, store descriptors, session key, session, message, hit)
