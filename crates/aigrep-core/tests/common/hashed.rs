//! A stand-in Semantic model for the perf corpus: a pseudo-random unit vector of the real
//! model's width (384) per text, from a hash of the text, so embedding 5k Sessions takes seconds.
//! Shared with `crates/aigrep-mcp/tests` through `#[path]`.

use aigrep_core::semantic::Vectorizer;

/// Tags its vectors with the model id it holds.
pub struct Hashed(pub String);

impl Vectorizer for Hashed {
    fn id(&self) -> &str {
        &self.0
    }

    fn embed(&self, texts: &[&str]) -> aigrep_core::Result<Vec<Vec<f32>>> {
        Ok(texts
            .iter()
            .map(|text| {
                let mut x = text.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
                    (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
                }) | 1;
                let v: Vec<f32> = (0..384)
                    .map(|_| {
                        x ^= x << 13;
                        x ^= x >> 7;
                        x ^= x << 17;
                        (x >> 40) as f32 / (1u64 << 24) as f32 - 0.5
                    })
                    .collect();
                let norm = v.iter().map(|a| a * a).sum::<f32>().sqrt();
                v.into_iter().map(|a| a / norm).collect()
            })
            .collect())
    }
}
