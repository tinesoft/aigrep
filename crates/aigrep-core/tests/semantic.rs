//! Seam 1: semantic search through the facade, with the tiny test model in
//! `fixtures/semantic/tiny` (random weights, the real file formats). No test downloads anything.

mod common;

use std::path::{Path, PathBuf};

use aigrep_core::semantic::{SemanticModel, Vectorizer};
use aigrep_core::{Aigrep, Error, MatchMode, Query, Role, Search};
use common::Fixture;

/// The tiny test model, as a folder.
fn tiny_model() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/semantic/tiny")
}

/// The tiny test model packed as a tar file in `dir`, as a model asset is.
fn tiny_model_tar(dir: &Path) -> PathBuf {
    let path = dir.join("tiny.tar");
    let mut tar = tar::Builder::new(std::fs::File::create(&path).unwrap());
    for entry in std::fs::read_dir(tiny_model()).unwrap() {
        let entry = entry.unwrap();
        tar.append_path_with_name(entry.path(), entry.file_name())
            .unwrap();
    }
    tar.finish().unwrap();
    path
}

fn indexed(fx: &Fixture) -> Aigrep {
    let mut core = Aigrep::open(fx.env()).unwrap();
    core.rescan(&mut |_| {}).unwrap();
    core
}

/// `fx` indexed, with the tiny model installed and every message embedded.
fn semantic(fx: &Fixture) -> Aigrep {
    let mut core = indexed(fx);
    let scratch = tempfile::TempDir::new().unwrap();
    core.install_semantic_model(&tiny_model_tar(scratch.path()))
        .unwrap();
    core.embed_missing(&mut |_, _| {}).unwrap();
    core
}

fn semantic_query(text: &str) -> Query {
    Query::new(text, MatchMode::Semantic).with_max_hits(None)
}

/// (role, text) of every hit, best session first.
fn hits(results: &Search) -> Vec<(Role, String)> {
    results
        .groups
        .iter()
        .flat_map(|g| &g.sessions)
        .flat_map(|s| &s.hits)
        .map(|h| (h.role, h.text.clone()))
        .collect()
}

/// The best hit: the one in the most relevant session with the highest score.
fn best_hit(results: &Search) -> (Role, String) {
    let mut sessions: Vec<_> = results.groups.iter().flat_map(|g| &g.sessions).collect();
    sessions.sort_by(|a, b| b.relevance.total_cmp(&a.relevance));
    let hit = sessions[0]
        .hits
        .iter()
        .max_by(|a, b| a.hit.score.total_cmp(&b.hit.score))
        .unwrap();
    (hit.role, hit.text.clone())
}

const WHY: &str = "Why does the API client keep failing with a Rate Limit error?";

#[test]
fn a_semantic_query_finds_the_message_it_means_first() {
    let fx = Fixture::new("cla");
    let core = semantic(&fx);
    let results = core.search(&semantic_query(WHY)).unwrap();
    assert_eq!(best_hit(&results), (Role::User, WHY.to_string()));
}

#[test]
fn every_hit_carries_its_similarity_and_only_literal_matches_carry_ranges() {
    let fx = Fixture::new("cla");
    let core = semantic(&fx);
    let results = core.search(&semantic_query(WHY)).unwrap();
    let all: Vec<_> = results
        .groups
        .iter()
        .flat_map(|g| &g.sessions)
        .flat_map(|s| &s.hits)
        .collect();
    assert!(all.len() > 1);
    let own = all.iter().find(|h| h.text == WHY).unwrap();
    let sim = own.hit.similarity.unwrap();
    assert!((sim - 1.0).abs() < 0.02, "its own text is ~1 alike: {sim}");
    for h in &all {
        let sim = h
            .hit
            .similarity
            .expect("a user or agent message has a similarity");
        assert!((0.0..=1.0).contains(&sim), "{sim}");
        // Only WHY holds every word of WHY.
        assert_eq!(h.hit.ranges.is_empty(), h.text != WHY, "{}", h.text);
    }
}

#[test]
fn the_message_best_by_meaning_and_by_words_ranks_first() {
    let fx = Fixture::new("cla");
    let core = semantic(&fx);
    let results = core.search(&semantic_query(WHY)).unwrap();
    assert_eq!(best_hit(&results), (Role::User, WHY.to_string()));
    assert_eq!(results.groups[0].sessions[0].relevance, 1.0);
}

#[test]
fn only_user_and_agent_messages_are_matched_by_meaning() {
    let fx = Fixture::new("cla");
    let core = semantic(&fx);
    let tool = core
        .search(&Query::literal("role:tool").with_max_hits(None))
        .unwrap();
    assert!(hits(&tool).is_empty(), "role: alone lists sessions");
    let tool = core
        .search(&Query::literal("retry role:tool").with_max_hits(None))
        .unwrap();
    let (_, text) = hits(&tool).into_iter().next().expect("a tool message");

    let results = core.search(&semantic_query(&text)).unwrap();
    let all: Vec<_> = results
        .groups
        .iter()
        .flat_map(|g| &g.sessions)
        .flat_map(|s| &s.hits)
        .collect();
    assert!(all
        .iter()
        .any(|h| matches!(h.role, Role::User | Role::Agent)));
    for h in all {
        if !matches!(h.role, Role::User | Role::Agent) {
            // A tool message is a Hit only by its words: it has no vector.
            assert!(
                !h.hit.ranges.is_empty() && h.hit.similarity.is_none(),
                "{h:?}"
            );
        }
    }
}

#[test]
fn facets_and_minus_terms_narrow_a_semantic_query() {
    let fx = Fixture::new("cla");
    let core = semantic(&fx);
    let agent = core
        .search(&semantic_query(&format!("{WHY} role:agent")))
        .unwrap();
    assert!(!hits(&agent).is_empty());
    assert!(hits(&agent).iter().all(|(r, _)| *r == Role::Agent));

    let without = core
        .search(&semantic_query(&format!("{WHY} -backoff")))
        .unwrap();
    let sessions: Vec<&str> = without
        .groups
        .iter()
        .flat_map(|g| &g.sessions)
        .map(|s| s.session.key.id.as_str())
        .collect();
    assert!(
        !sessions.contains(&"11111111-1111-4111-8111-111111111111"),
        "{sessions:?}"
    );
}

#[test]
fn a_semantic_query_without_free_text_lists_sessions_by_recency() {
    let fx = Fixture::new("cla");
    let core = semantic(&fx);
    let semantic = core.search(&semantic_query("harness:cla")).unwrap();
    let literal = core
        .search(&Query::literal("harness:cla").with_max_hits(None))
        .unwrap();
    assert_eq!(semantic, literal);
}

#[test]
fn without_the_model_a_semantic_query_is_off() {
    let fx = Fixture::new("cla");
    let mut core = indexed(&fx);
    assert!(matches!(
        core.search(&semantic_query(WHY)),
        Err(Error::SemanticOff)
    ));
    assert!(matches!(
        core.embed_missing(&mut |_, _| {}),
        Err(Error::SemanticOff)
    ));
    assert_eq!(
        Error::SemanticOff.to_string(),
        "semantic search is off · enable with aigrep index --semantic"
    );
}

#[test]
fn the_model_is_installed_from_a_tar_or_a_folder_under_the_semantic_dir() {
    for from_tar in [true, false] {
        let fx = Fixture::new("cla");
        let mut core = indexed(&fx);
        let scratch = tempfile::TempDir::new().unwrap();
        let source = if from_tar {
            tiny_model_tar(scratch.path())
        } else {
            tiny_model()
        };
        let manifest = core.install_semantic_model(&source).unwrap();
        assert_eq!(manifest.id, "tiny-test");
        assert_eq!(manifest.dims, 16);
        let dir = fx.env().semantic_dir().join("tiny-test");
        let mut names: Vec<&str> = manifest.files.iter().map(|f| f.name.as_str()).collect();
        names.sort();
        assert_eq!(
            names,
            [
                "aigrep-model.json",
                "config.json",
                "model.safetensors",
                "tokenizer.json"
            ]
        );
        for file in &manifest.files {
            let bytes = std::fs::read(dir.join(&file.name)).unwrap();
            assert_eq!(bytes, std::fs::read(tiny_model().join(&file.name)).unwrap());
            assert_eq!(file.sha256.len(), 64);
        }
        assert!(dir.join("manifest.json").is_file());
        assert_eq!(
            aigrep_core::semantic::installed(&fx.env()).unwrap(),
            Some(manifest)
        );
    }
}

#[test]
fn the_semantic_dir_is_in_the_data_dir_even_when_the_index_is_in_the_cache() {
    let home = tempfile::TempDir::new().unwrap();
    let env = aigrep_core::Env::new(
        home.path().into(),
        home.path().join("data"),
        Vec::<(String, String)>::new(),
    )
    .with_cache_dir(home.path().join("cache"))
    .with_index_location(aigrep_core::config::IndexLocation::Cache);
    assert_eq!(env.index_dir(), home.path().join("cache/aigrep"));
    assert_eq!(env.semantic_dir(), home.path().join("data/aigrep/semantic"));
}

#[test]
fn a_model_that_does_not_load_is_refused_and_nothing_is_kept() {
    let fx = Fixture::new("cla");
    let mut core = indexed(&fx);
    let bad = tempfile::TempDir::new().unwrap();
    for entry in std::fs::read_dir(tiny_model()).unwrap() {
        let entry = entry.unwrap();
        std::fs::copy(entry.path(), bad.path().join(entry.file_name())).unwrap();
    }
    let weights = bad.path().join("model.safetensors");
    let bytes = std::fs::read(&weights).unwrap();
    std::fs::write(&weights, &bytes[..bytes.len() / 2]).unwrap();

    assert!(matches!(
        core.install_semantic_model(bad.path()),
        Err(Error::Semantic(_))
    ));
    std::fs::remove_file(&weights).unwrap();
    assert!(matches!(
        core.install_semantic_model(bad.path()),
        Err(Error::Semantic(_))
    ));
    let left: Vec<_> = std::fs::read_dir(fx.env().semantic_dir())
        .unwrap()
        .collect();
    assert!(left.is_empty(), "{left:?}");
    assert!(matches!(
        core.search(&semantic_query(WHY)),
        Err(Error::SemanticOff)
    ));
}

#[test]
fn a_message_is_embedded_from_its_first_512_tokens_only() {
    let fx = Fixture::empty();
    Aigrep::open(fx.env())
        .unwrap()
        .install_semantic_model(&tiny_model())
        .unwrap();
    let model = SemanticModel::installed(&fx.env()).unwrap().unwrap();
    // 600 words: past 512 tokens, whatever follows changes nothing.
    let long = "rate limit ".repeat(300);
    let a = format!("{long} the client retries without backoff");
    let b = format!("{long} auth token expired");
    let short_a = "rate limit the client retries";
    let short_b = "rate limit auth token expired";
    let v = model.embed(&[&a, &b, short_a, short_b]).unwrap();
    assert_eq!(v[0], v[1]);
    assert_ne!(v[2], v[3]);
}

/// Wraps the real model and keeps every text it is given.
struct Watching<'a> {
    model: &'a SemanticModel,
    given: std::cell::RefCell<Vec<String>>,
}

impl Vectorizer for Watching<'_> {
    fn id(&self) -> &str {
        self.model.id()
    }

    fn embed(&self, texts: &[&str]) -> aigrep_core::Result<Vec<Vec<f32>>> {
        self.given
            .borrow_mut()
            .extend(texts.iter().map(|t| t.to_string()));
        self.model.embed(texts)
    }

    fn chunks(&self, text: &str) -> aigrep_core::Result<Vec<std::ops::Range<usize>>> {
        self.model.chunks(text)
    }

    fn query_prefix(&self) -> &str {
        self.model.query_prefix()
    }

    fn passage_prefix(&self) -> &str {
        self.model.passage_prefix()
    }
}

/// The fake secrets planted in `fixtures/secrets` (random; not real credentials).
const PLANTED: [&str; 3] = [
    "ghp_eJGSSuZoaI0pNbmzNeN6vtVu8JfWJ7pq3wET",
    "ghp_bY6eNZV0oEhTzxePtzPeV0RFSWNAO9kndyTZ",
    "Q4yWzSDWQwzSuL8tJNonKSf6e5vX",
];

#[test]
fn a_planted_secret_never_reaches_the_semantic_model() {
    let fx = Fixture::new("secrets");
    let mut core = indexed(&fx);
    core.install_semantic_model(&tiny_model()).unwrap();
    let model = SemanticModel::installed(&fx.env()).unwrap().unwrap();
    let watching = Watching {
        model: &model,
        given: Default::default(),
    };
    let embedded = core.embed_missing_with(&watching, &mut |_, _| {}).unwrap();
    let given = watching.given.into_inner();
    assert_eq!(embedded, given.len());
    assert!(
        given
            .iter()
            .any(|t| t.contains("planted token ghp_…████████")),
        "{given:?}"
    );
    for text in &given {
        for secret in PLANTED {
            assert!(!text.contains(secret), "{secret} reached the model");
        }
    }
}

#[test]
fn every_message_is_embedded_once_and_again_after_a_model_switch() {
    let fx = Fixture::new("cla");
    let mut core = semantic(&fx);
    assert_eq!(core.embed_missing(&mut |_, _| {}).unwrap(), 0);

    let other = tempfile::TempDir::new().unwrap();
    for entry in std::fs::read_dir(tiny_model()).unwrap() {
        let entry = entry.unwrap();
        std::fs::copy(entry.path(), other.path().join(entry.file_name())).unwrap();
    }
    let spec = other.path().join("aigrep-model.json");
    let text = std::fs::read_to_string(&spec).unwrap();
    std::fs::write(&spec, text.replace("tiny-test", "tiny-other")).unwrap();
    core.install_semantic_model(other.path()).unwrap();
    assert!(!fx.env().semantic_dir().join("tiny-test").exists());

    let mut progress = vec![];
    let again = core
        .embed_missing(&mut |done, total| progress.push((done, total)))
        .unwrap();
    assert!(again > 0);
    assert_eq!(progress.last(), Some(&(again, again)));
    assert_eq!(core.embed_missing(&mut |_, _| {}).unwrap(), 0);
    let results = core.search(&semantic_query(WHY)).unwrap();
    assert_eq!(best_hit(&results), (Role::User, WHY.to_string()));
}

#[test]
fn a_session_leaving_the_index_takes_its_vectors_with_it() {
    let fx = Fixture::new("cla");
    let mut core = semantic(&fx);
    let session = "11111111-1111-4111-8111-111111111111";
    let before = core.search(&semantic_query(WHY)).unwrap();
    assert!(before
        .groups
        .iter()
        .flat_map(|g| &g.sessions)
        .any(|s| s.session.key.id == session));

    std::fs::remove_file(
        fx.home
            .path()
            .join(format!(".claude/projects/-tmp-demo/{session}.jsonl")),
    )
    .unwrap();
    core.rescan(&mut |_| {}).unwrap();
    assert_eq!(core.prune_removed().unwrap(), 1);
    let after = core.search(&semantic_query(WHY)).unwrap();
    assert!(!after
        .groups
        .iter()
        .flat_map(|g| &g.sessions)
        .any(|s| s.session.key.id == session));
    assert_eq!(core.embed_missing(&mut |_, _| {}).unwrap(), 0);
}

/// Writes a Claude Code session `sid` under `fx`'s home holding one user message per text.
fn claude_session(fx: &Fixture, sid: &str, texts: &[&str]) -> PathBuf {
    let dir = fx.home.path().join(".claude/projects/-tmp-long");
    std::fs::create_dir_all(&dir).unwrap();
    let lines: Vec<String> = texts
        .iter()
        .enumerate()
        .map(|(i, text)| {
            serde_json::json!({
                "parentUuid": null, "isSidechain": false, "userType": "external",
                "cwd": "/tmp/long", "sessionId": sid, "version": "2.1.341",
                "timestamp": format!("2026-11-03T10:{i:02}:00.000Z"),
                "uuid": format!("u-{i}"), "type": "user",
                "message": {"role": "user", "content": text},
            })
            .to_string()
        })
        .collect();
    let path = dir.join(format!("{sid}.jsonl"));
    std::fs::write(&path, lines.join("\n") + "\n").unwrap();
    path
}

/// Filler past the model's 512 tokens, every line distinct: `line 0 . line 1 . …`.
fn filler(lines: usize) -> String {
    (0..lines).map(|i| format!("line {i} . ")).collect()
}

const TAIL: &str = "the client retry has no backoff";

#[test]
fn a_query_matching_only_the_end_of_a_long_message_finds_it() {
    let fx = Fixture::empty();
    let head = filler(150);
    let long = format!("{head}{}", format!("{TAIL} . ").repeat(30));
    let control = format!("{head}{}", "auth token expired . ".repeat(30));
    claude_session(
        &fx,
        "66666666-6666-4666-8666-666666666666",
        &[&long, &control],
    );
    let core = semantic(&fx);
    let results = core.search(&semantic_query(TAIL)).unwrap();
    let best = results
        .groups
        .iter()
        .flat_map(|g| &g.sessions)
        .flat_map(|s| &s.hits)
        .max_by(|a, b| a.hit.score.total_cmp(&b.hit.score))
        .unwrap();
    assert_eq!(best.text, long);
    // The caller knows which part of the text matched: the end, not the start.
    let chunk = best
        .hit
        .best_chunk
        .clone()
        .expect("a semantic hit has a best chunk");
    assert!(chunk.start > 0 && chunk.end == long.len(), "{chunk:?}");
    assert!(best.text[chunk].contains(TAIL));
}

#[test]
fn semantic_coverage_is_the_share_of_user_and_agent_messages_with_a_vector() {
    let fx = Fixture::new("cla");
    let mut core = indexed(&fx);
    assert_eq!(core.semantic_status().unwrap(), None, "off without a model");

    core.install_semantic_model(&tiny_model()).unwrap();
    let before = core.semantic_status().unwrap().expect("a model");
    assert_eq!(before.model, "tiny-test");
    assert_eq!(before.embedded, 0);
    assert!(before.total > 0);
    assert_eq!(before.coverage(), 0.0);
    let model_bytes: u64 = aigrep_core::semantic::installed(&fx.env())
        .unwrap()
        .unwrap()
        .files
        .iter()
        .map(|f| f.size)
        .sum();
    assert!(
        before.bytes >= model_bytes,
        "{} < {model_bytes}",
        before.bytes
    );

    let embedded = core.embed_missing(&mut |_, _| {}).unwrap();
    let after = core.semantic_status().unwrap().unwrap();
    assert_eq!((after.embedded, after.total), (embedded, before.total));
    assert_eq!(after.coverage(), 1.0);
    assert!(after.bytes > before.bytes, "vectors take space too");
}

#[test]
fn an_empty_index_is_fully_covered() {
    let fx = Fixture::empty();
    let mut core = indexed(&fx);
    core.install_semantic_model(&tiny_model()).unwrap();
    let status = core.semantic_status().unwrap().unwrap();
    assert_eq!((status.embedded, status.total), (0, 0));
    assert_eq!(status.coverage(), 1.0);
}

/// Wraps the real model and fails once it has embedded `left` batches: an interrupted run.
struct Interrupted<'a> {
    model: &'a SemanticModel,
    left: std::cell::Cell<usize>,
}

impl Vectorizer for Interrupted<'_> {
    fn id(&self) -> &str {
        self.model.id()
    }

    fn embed(&self, texts: &[&str]) -> aigrep_core::Result<Vec<Vec<f32>>> {
        if self.left.get() == 0 {
            return Err(aigrep_core::Error::Semantic("interrupted".into()));
        }
        self.left.set(self.left.get() - 1);
        self.model.embed(texts)
    }

    fn chunks(&self, text: &str) -> aigrep_core::Result<Vec<std::ops::Range<usize>>> {
        self.model.chunks(text)
    }

    fn passage_prefix(&self) -> &str {
        self.model.passage_prefix()
    }
}

#[test]
fn an_interrupted_run_keeps_its_batches_and_the_next_run_continues() {
    let fx = Fixture::all();
    let mut core = indexed(&fx);
    core.install_semantic_model(&tiny_model()).unwrap();
    let model = SemanticModel::installed(&fx.env()).unwrap().unwrap();
    let total = core.semantic_status().unwrap().unwrap().total;
    assert!(total > 32, "more than one batch: {total}");

    let interrupted = Interrupted {
        model: &model,
        left: 1.into(),
    };
    let mut progress = vec![];
    assert!(core
        .embed_missing_with(&interrupted, &mut |done, todo| progress.push((done, todo)))
        .is_err());
    assert_eq!(progress, [(32, total)]);
    let kept = core.semantic_status().unwrap().unwrap();
    assert_eq!(kept.embedded, 32);
    assert!(kept.coverage() > 0.0 && kept.coverage() < 1.0);

    assert_eq!(core.embed_missing(&mut |_, _| {}).unwrap(), total - 32);
    assert_eq!(core.semantic_status().unwrap().unwrap().coverage(), 1.0);
}

/// Regenerates `fixtures/semantic/tiny`: a 1-layer, 16-wide BERT with random weights stored as
/// f16 safetensors, a WordPiece tokenizer over a small vocabulary, and its `aigrep-model.json`.
/// Run with `cargo test -p aigrep-core --test semantic -- --ignored regenerate`.
#[test]
#[ignore = "writes the checked-in test model"]
fn regenerate_the_tiny_test_model() {
    use candle_core::{DType, Device};
    use candle_nn::{VarBuilder, VarMap};
    use candle_transformers::models::bert::{BertModel, Config};
    use tokenizers::models::wordpiece::WordPiece;
    use tokenizers::normalizers::bert::BertNormalizer;
    use tokenizers::pre_tokenizers::bert::BertPreTokenizer;
    use tokenizers::processors::bert::BertProcessing;

    let dir = tiny_model();
    std::fs::create_dir_all(&dir).unwrap();

    let mut vocab: Vec<String> = ["[PAD]", "[UNK]", "[CLS]", "[SEP]", "[MASK]"]
        .map(String::from)
        .to_vec();
    let chars = "abcdefghijklmnopqrstuvwxyz0123456789";
    vocab.extend(chars.chars().map(String::from));
    vocab.extend(chars.chars().map(|c| format!("##{c}")));
    vocab.extend(
        ".,:;!?'\"()[]{}<>/\\-_=+*&%$#@`~|"
            .chars()
            .map(String::from),
    );
    vocab.extend(
        "the rate limit retry backoff api client error token auth expired failing request \
         requests delay test cargo build file path model session message user agent tool"
            .split_whitespace()
            .map(String::from),
    );
    let scratch = tempfile::TempDir::new().unwrap();
    let vocab_file = scratch.path().join("vocab.txt");
    std::fs::write(&vocab_file, vocab.join("\n") + "\n").unwrap();
    let wordpiece = WordPiece::builder()
        .files(vocab_file.display().to_string())
        .unk_token("[UNK]".into())
        .build()
        .unwrap();
    let mut tokenizer = tokenizers::Tokenizer::new(wordpiece);
    tokenizer
        .with_normalizer(Some(BertNormalizer::new(true, true, None, true)))
        .unwrap();
    tokenizer.with_pre_tokenizer(Some(BertPreTokenizer));
    tokenizer.with_post_processor(Some(BertProcessing::new(
        ("[SEP]".into(), 3),
        ("[CLS]".into(), 2),
    )));
    tokenizer.save(dir.join("tokenizer.json"), true).unwrap();

    let config = serde_json::json!({
        "architectures": ["BertModel"],
        "model_type": "bert",
        "vocab_size": vocab.len(),
        "hidden_size": 16,
        "num_hidden_layers": 1,
        "num_attention_heads": 2,
        "intermediate_size": 32,
        "hidden_act": "gelu",
        "hidden_dropout_prob": 0.0,
        "attention_probs_dropout_prob": 0.0,
        "max_position_embeddings": 512,
        "type_vocab_size": 2,
        "initializer_range": 0.02,
        "layer_norm_eps": 1e-12,
        "pad_token_id": 0,
        "position_embedding_type": "absolute",
        "classifier_dropout": null
    });
    std::fs::write(
        dir.join("config.json"),
        serde_json::to_string_pretty(&config).unwrap(),
    )
    .unwrap();
    let config: Config = serde_json::from_value(config).unwrap();
    let varmap = VarMap::new();
    let vb = VarBuilder::from_varmap(&varmap, DType::F32, &Device::Cpu);
    BertModel::load(vb, &config).unwrap();
    let tensors: std::collections::HashMap<String, candle_core::Tensor> = varmap
        .data()
        .lock()
        .unwrap()
        .iter()
        .map(|(name, var)| (name.clone(), var.as_tensor().to_dtype(DType::F16).unwrap()))
        .collect();
    candle_core::safetensors::save(&tensors, dir.join("model.safetensors")).unwrap();

    let spec = serde_json::json!({
        "id": "tiny-test",
        "dims": 16,
        "max_tokens": 512,
        "pooling": "cls",
        "query_prefix": "",
        "passage_prefix": ""
    });
    std::fs::write(
        dir.join("aigrep-model.json"),
        serde_json::to_string_pretty(&spec).unwrap(),
    )
    .unwrap();
}

#[test]
fn a_long_message_is_embedded_in_overlapping_chunks_that_never_carry_a_secret() {
    let fx = Fixture::empty();
    let sid = "77777777-7777-4777-8777-777777777777";
    // The secret sits past the first 512 tokens: only a later chunk holds its place.
    let tail: String = (0..60).map(|i| format!("end {i} . ")).collect();
    let long = format!("{}planted token {} . {tail}", filler(150), PLANTED[0]);
    let file = claude_session(&fx, sid, &[&long, "a short one"]);
    let mut core = indexed(&fx);
    core.install_semantic_model(&tiny_model()).unwrap();
    let model = SemanticModel::installed(&fx.env()).unwrap().unwrap();
    let watching = Watching {
        model: &model,
        given: Default::default(),
    };
    assert_eq!(
        core.embed_missing_with(&watching, &mut |_, _| {}).unwrap(),
        2
    );
    let given = watching.given.into_inner();
    let (chunks, short): (Vec<&String>, Vec<&String>) =
        given.iter().partition(|t| *t != "a short one");
    assert_eq!(short, ["a short one"]);
    assert!(chunks.len() >= 2, "{chunks:?}");
    let redacted = long.replace(PLANTED[0], "ghp_…████████");
    assert!(redacted.starts_with(chunks[0].as_str()));
    assert!(redacted.ends_with(chunks.last().unwrap().as_str()));
    for pair in chunks.windows(2) {
        let (a, b) = (
            redacted.find(pair[0].as_str()).unwrap(),
            redacted.find(pair[1].as_str()).unwrap(),
        );
        assert!(
            a < b && b < a + pair[0].len(),
            "chunks {a} and {b} don't overlap"
        );
    }
    assert!(chunks
        .iter()
        .any(|c| c.contains("planted token ghp_…████████")));
    for text in &given {
        assert!(!text.contains(PLANTED[0]), "the secret reached the model");
    }

    // Every chunk goes with its Session.
    std::fs::remove_file(file).unwrap();
    core.rescan(&mut |_| {}).unwrap();
    core.prune_removed().unwrap();
    let results = core.search(&semantic_query("planted token")).unwrap();
    assert!(hits(&results).is_empty(), "{:?}", hits(&results));
}

/// A copy of the tiny model in `dir` whose `aigrep-model.json` asks for e5's prefixes.
fn tiny_e5_model(dir: &Path) -> PathBuf {
    for entry in std::fs::read_dir(tiny_model()).unwrap() {
        let entry = entry.unwrap();
        std::fs::copy(entry.path(), dir.join(entry.file_name())).unwrap();
    }
    let spec = dir.join("aigrep-model.json");
    let mut json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&spec).unwrap()).unwrap();
    json["id"] = "tiny-e5".into();
    json["query_prefix"] = "query: ".into();
    json["passage_prefix"] = "passage: ".into();
    std::fs::write(&spec, json.to_string()).unwrap();
    dir.to_path_buf()
}

fn cosine(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// The similarity of the hit whose text is `text`.
fn similarity_of(results: &Search, text: &str) -> f32 {
    results
        .groups
        .iter()
        .flat_map(|g| &g.sessions)
        .flat_map(|s| &s.hits)
        .find(|h| h.text == text)
        .unwrap()
        .hit
        .similarity
        .unwrap()
}

#[test]
fn e5_prefixes_are_put_before_the_query_and_each_passage_when_the_manifest_asks() {
    let fx = Fixture::new("cla");
    let mut core = indexed(&fx);
    let scratch = tempfile::TempDir::new().unwrap();
    core.install_semantic_model(&tiny_e5_model(scratch.path()))
        .unwrap();
    let model = SemanticModel::installed(&fx.env()).unwrap().unwrap();
    let watching = Watching {
        model: &model,
        given: Default::default(),
    };
    core.embed_missing_with(&watching, &mut |_, _| {}).unwrap();
    let given = watching.given.into_inner();
    assert!(given.contains(&format!("passage: {WHY}")), "{given:?}");
    assert!(
        given.iter().all(|t| t.starts_with("passage: ")),
        "{given:?}"
    );

    // The Query is embedded as `query: …`, the Message as `passage: …`.
    let v = model
        .embed(&[&format!("query: {WHY}"), &format!("passage: {WHY}")])
        .unwrap();
    let expected = cosine(&v[0], &v[1]);
    assert!(
        expected < 0.98,
        "the prefixes must change the vectors: {expected}"
    );
    let score = similarity_of(&core.search(&semantic_query(WHY)).unwrap(), WHY);
    assert!((score - expected).abs() < 0.01, "{score} vs {expected}");
}

#[test]
fn without_prefixes_in_the_manifest_texts_are_embedded_as_they_are() {
    let fx = Fixture::new("cla");
    let mut core = indexed(&fx);
    core.install_semantic_model(&tiny_model()).unwrap();
    let model = SemanticModel::installed(&fx.env()).unwrap().unwrap();
    let watching = Watching {
        model: &model,
        given: Default::default(),
    };
    core.embed_missing_with(&watching, &mut |_, _| {}).unwrap();
    assert!(watching.given.borrow().contains(&WHY.to_string()));
    let score = similarity_of(&core.search(&semantic_query(WHY)).unwrap(), WHY);
    assert!(score > 0.99, "{score}");
}

/// A copy of the tiny model in `dir`, its `aigrep-model.json` changed by `edit`.
fn tiny_model_with(dir: &Path, edit: impl FnOnce(&mut serde_json::Value)) -> PathBuf {
    for entry in std::fs::read_dir(tiny_model()).unwrap() {
        let entry = entry.unwrap();
        std::fs::copy(entry.path(), dir.join(entry.file_name())).unwrap();
    }
    let spec = dir.join("aigrep-model.json");
    let mut json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&spec).unwrap()).unwrap();
    edit(&mut json);
    std::fs::write(&spec, json.to_string()).unwrap();
    dir.to_path_buf()
}

/// `fx` indexed and embedded with a tiny model whose threshold is `threshold`.
fn semantic_with_threshold(fx: &Fixture, threshold: f32) -> Aigrep {
    let mut core = indexed(fx);
    let scratch = tempfile::TempDir::new().unwrap();
    core.install_semantic_model(&tiny_model_with(scratch.path(), |j| {
        j["id"] = "tiny-strict".into();
        j["threshold"] = threshold.into();
    }))
    .unwrap();
    core.embed_missing(&mut |_, _| {}).unwrap();
    core
}

/// The sorted texts of every hit.
fn texts(results: &Search) -> Vec<String> {
    let mut texts: Vec<String> = hits(results).into_iter().map(|(_, t)| t).collect();
    texts.sort();
    texts
}

#[test]
fn a_message_below_the_models_threshold_is_no_hit_unless_it_matches_literally() {
    let fx = Fixture::new("cla");
    // Above any similarity: only literal matches are left.
    let core = semantic_with_threshold(&fx, 1.5);
    let literal = core
        .search(&Query::literal("rate limit").with_max_hits(None))
        .unwrap();
    let results = core.search(&semantic_query("rate limit")).unwrap();
    assert_eq!(texts(&results), texts(&literal));
    assert!(hits(&results).len() > 1);
    assert!(results
        .groups
        .iter()
        .flat_map(|g| &g.sessions)
        .flat_map(|s| &s.hits)
        .all(|h| !h.hit.ranges.is_empty()));

    // Nothing close enough in meaning, nothing holding the words: no Hit at all.
    let results = core.search(&semantic_query("zebra quantum")).unwrap();
    assert_eq!(results.hit_count, 0, "{:?}", hits(&results));
    assert_eq!(results.session_count, 0);
}

#[test]
fn with_a_low_threshold_messages_count_by_meaning_alone_up_to_200() {
    let fx = Fixture::new("cla");
    let core = semantic_with_threshold(&fx, -1.0);
    let results = core.search(&semantic_query("zebra quantum")).unwrap();
    assert!(results.hit_count > 0);
    assert!(results.hit_count <= 200);
}

#[test]
fn a_local_model_without_a_threshold_gets_the_default_models() {
    let fx = Fixture::new("cla");
    let mut core = indexed(&fx);
    let scratch = tempfile::TempDir::new().unwrap();
    // A local model naming no threshold, which aigrep pins none for.
    core.install_semantic_model(&tiny_model_with(scratch.path(), |j| {
        j.as_object_mut().unwrap().remove("threshold");
    }))
    .unwrap();
    let installed = aigrep_core::semantic::installed(core.env())
        .unwrap()
        .unwrap();
    let english = aigrep_core::semantic::builtin_threshold("english");
    assert!(english.is_some());
    assert_eq!(installed.threshold(), english);
    assert_eq!(installed.tuning().threshold, english);
}

#[test]
fn the_built_in_thresholds_are_the_manifests() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("semantic-models.json");
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    for model in json["models"].as_array().unwrap() {
        let id = model["id"].as_str().unwrap();
        let threshold = model["threshold"].as_f64().map(|t| t as f32);
        assert!(threshold.is_some(), "{id} has a tuned threshold");
        assert_eq!(
            aigrep_core::semantic::builtin_threshold(id),
            threshold,
            "{id}"
        );
    }
    assert_eq!(aigrep_core::semantic::builtin_threshold("tiny-test"), None);
}

#[test]
fn a_hit_by_meaning_alone_shows_its_best_chunk_of_a_long_message() {
    let fx = Fixture::empty();
    let head = filler(150);
    let long = format!("{head}{}", "auth token expired . ".repeat(30));
    claude_session(&fx, "77777777-7777-4777-8777-777777777777", &[&long]);
    let core = semantic(&fx);
    // `zebra` is in no message: a Hit by meaning only.
    let results = core
        .search(&semantic_query("auth token expired zebra"))
        .unwrap();
    let hit = results
        .groups
        .iter()
        .flat_map(|g| &g.sessions)
        .flat_map(|s| &s.hits)
        .next()
        .expect("a hit by meaning");
    assert!(hit.hit.ranges.is_empty());
    let chunk = hit.hit.best_chunk.clone().unwrap();
    assert!(chunk.start > 0 && chunk.end == long.len(), "{chunk:?}");
    // The text is the best chunk; `best_chunk` still points into the whole message.
    assert_eq!(hit.text, long[chunk]);
    assert!(hit.text.len() < long.len());
}

#[test]
fn a_new_version_of_the_same_model_drops_every_vector_of_the_old_one() {
    let fx = Fixture::new("cla");
    let mut core = semantic(&fx);
    assert_eq!(core.semantic_status().unwrap().unwrap().coverage(), 1.0);

    // Same id, other files: its vectors can't be compared with the old ones.
    let newer = tempfile::TempDir::new().unwrap();
    tiny_model_with(newer.path(), |_| {});
    std::fs::write(newer.path().join("NOTICE"), "v2").unwrap();
    core.install_semantic_model(newer.path()).unwrap();
    let status = core.semantic_status().unwrap().unwrap();
    assert_eq!(status.model, "tiny-test");
    assert_eq!(status.embedded, 0);
    assert!(core.embed_missing(&mut |_, _| {}).unwrap() > 0);

    // The very same files again keep them.
    core.install_semantic_model(newer.path()).unwrap();
    assert_eq!(core.semantic_status().unwrap().unwrap().coverage(), 1.0);
}

#[test]
fn turning_semantic_search_off_deletes_the_model_and_every_vector() {
    let fx = Fixture::new("cla");
    let mut core = semantic(&fx);
    let status = core.semantic_status().unwrap().unwrap();

    let removed = core.remove_semantic_model().unwrap();
    assert_eq!(removed, Some(status));
    assert!(core.semantic_status().unwrap().is_none());
    assert!(!fx.env().semantic_dir().exists());
    assert!(matches!(
        core.search(&semantic_query(WHY)),
        Err(Error::SemanticOff)
    ));
    // Turned on again, nothing is left from before.
    let scratch = tempfile::TempDir::new().unwrap();
    core.install_semantic_model(&tiny_model_tar(scratch.path()))
        .unwrap();
    assert_eq!(core.semantic_status().unwrap().unwrap().embedded, 0);

    assert_eq!(
        core.remove_semantic_model().unwrap().map(|s| s.embedded),
        Some(0)
    );
    assert_eq!(core.remove_semantic_model().unwrap(), None);
}

#[test]
fn the_pinned_models_are_english_by_default_and_multilingual_from_aigreps_release() {
    let pinned = aigrep_core::semantic::Pinned::builtin();
    let ids: Vec<&str> = pinned.models.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, ["english", "multilingual"]);
    assert_eq!(pinned.default_model().id, "english");
    let english = pinned.model("english").unwrap();
    assert_eq!(english.source.repo, "Snowflake/snowflake-arctic-embed-xs");
    assert_eq!(english.asset.size, 45_872_128);
    assert_eq!(
        english.asset.url,
        "https://github.com/tinesoft/aigrep/releases/download/semantic-models-v1/aigrep-semantic-english-v1.tar"
    );
    assert_eq!(english.asset.host(), "github.com");
    assert_eq!(
        pinned.model("multilingual").unwrap().asset.size,
        252_425_216
    );
    assert!(pinned.model("local").is_none());
}

#[test]
fn an_installed_model_is_current_when_its_files_are_the_pinned_ones() {
    let fx = Fixture::new("cla");
    let mut core = indexed(&fx);
    let scratch = tempfile::TempDir::new().unwrap();
    let installed = core
        .install_semantic_model(&tiny_model_tar(scratch.path()))
        .unwrap();
    let mut pinned: aigrep_core::semantic::PinnedModel = serde_json::from_value(serde_json::json!({
        "id": "tiny-test",
        "source": { "repo": "aigrep/tiny" },
        "asset": { "name": "tiny.tar", "url": "http://127.0.0.1/tiny.tar", "size": 1, "sha256": "00" },
        "files": installed.files,
    }))
    .unwrap();
    assert!(pinned.is_installed_as(&installed));
    pinned.files[0].sha256 = "0".repeat(64);
    assert!(!pinned.is_installed_as(&installed));
    pinned.files = installed.files.clone();
    pinned.id = "english".into();
    assert!(!pinned.is_installed_as(&installed));
}

#[test]
fn a_session_opened_from_a_capped_semantic_search_gets_every_hit_it_has() {
    let fx = Fixture::new("cla");
    // Every user and agent message counts by meaning, then only literal matches do.
    for threshold in [-1.0, 1.5] {
        let core = semantic_with_threshold(&fx, threshold);
        for text in ["rate limit", "rate limit role:agent"] {
            let uncapped = core.search(&semantic_query(text)).unwrap();
            let capped = core
                .search(&semantic_query(text).with_max_hits(Some(1)))
                .unwrap();
            let opened: Vec<_> = capped
                .groups
                .iter()
                .flat_map(|g| &g.sessions)
                .filter(|s| s.hits.len() < s.hit_count)
                .collect();
            assert!(!opened.is_empty(), "{threshold} {text}");
            for session in opened {
                let mut expected: Vec<_> = uncapped
                    .groups
                    .iter()
                    .flat_map(|g| &g.sessions)
                    .find(|s| s.session.key == session.session.key)
                    .unwrap()
                    .hits
                    .iter()
                    .map(|h| {
                        (
                            h.hit.msg_idx,
                            h.hit.ranges.clone(),
                            h.hit.similarity,
                            h.text.clone(),
                        )
                    })
                    .collect();
                expected.sort_by_key(|h| h.0);
                let got: Vec<_> = core
                    .session_hits(&session.session.key, &semantic_query(text))
                    .unwrap()
                    .into_iter()
                    .map(|h| (h.hit.msg_idx, h.hit.ranges, h.hit.similarity, h.text))
                    .collect();
                assert_eq!(got.len(), session.hit_count, "{threshold} {text}");
                assert_eq!(got, expected, "{threshold} {text}");
            }
        }
    }
}
