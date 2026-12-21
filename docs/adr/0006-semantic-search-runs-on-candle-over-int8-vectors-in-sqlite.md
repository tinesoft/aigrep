# Semantic search runs on candle over int8 vectors in SQLite

aigrep runs its Semantic model with candle (pure Rust, synchronous) and the `tokenizers` crate, and
keeps one int8 vector per chunk of a user or agent Message in its own SQLite file, scanned in full
for each Query. candle adds about 1.2 MB compressed to every aigrep binary and runs on all five
release targets. It needs Rust 1.94 on x86_64 (see the amendment below). A full scan of 200k int8 vectors stays
well inside ADR 0005's 200 ms, at about 80 MB of disk.

## Considered options

- **ONNX Runtime (`ort`, `fastembed`).** Rejected: no current ONNX Runtime release supports macOS
  x64, current `ort` needs Rust 1.92, and its runtime library is 11–96 MB per platform.
- **tract.** Rejected, although its int8 models halve the download (about 24 MB English, 130 MB
  multilingual) and process past Messages about twice as fast: it adds about 3.4 MB to every
  binary, which every user pays for on every install, while only opted-in users download the
  model, once.
- **sqlite-vec or an HNSW index.** Rejected: a plain scan is fast enough at this scale, sqlite-vec
  is pre-1.0 with its ANN indexes still in alpha, and either one is a new dependency.
- **Keeping full-precision vectors to re-score the top results.** Rejected: about 9× the disk for
  a small ranking gain that blending in word matches already mostly covers.

## Consequences

candle reads safetensors, not int8 ONNX, so the downloads are larger than with tract. The first
`aigrep index --semantic` on a large history can take tens of minutes. If an Index grows past what a
full scan can do in 200 ms, revisit an ANN index before raising the budget.

## Amendment (2026-12-21): Rust 1.94

This ADR first said candle builds on the workspace's Rust 1.88. That was checked on aarch64 only.
On x86_64, candle-core 0.11.1 uses AVX-512 intrinsics that Rust 1.89 stabilized, and calls
`__cpuid_count` outside an `unsafe` block, which Rust accepts only from 1.94. The workspace's
`rust-version` is now 1.94. This weakens one reason given against `ort` (it needed Rust 1.92). The
others still hold: no ONNX Runtime for macOS x64, and an 11–96 MB runtime library.
