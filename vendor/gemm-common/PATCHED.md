# Patched copy of gemm-common 0.19.0

This is [gemm-common](https://crates.io/crates/gemm-common) 0.19.0, by sarah, MIT License (see
`LICENSE`), as published on crates.io, with one change: `#[target_feature(enable = "fp16")]` added
to four aarch64 f16 inline-asm helpers in `src/simd.rs`, so LLVM accepts their `.8h` instructions
when building for aarch64 Linux:

- `vmulq_f16`
- `vaddq_f16`
- `vfmaq_f16`
- `vfmaq_laneq_f16`

Nothing else differs (`diff -r` against the crates.io source shows only these four lines). The
root `Cargo.toml` puts it in place with `[patch.crates-io]`. Drop the copy once upstream fixes it.
