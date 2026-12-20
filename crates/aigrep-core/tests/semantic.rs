//! Seam 1: semantic search through the facade, with the tiny test model in
//! `fixtures/semantic/tiny` (random weights, the real file formats). No test downloads anything.

mod common;

use std::path::{Path, PathBuf};

use aigrep_core::semantic::{Embedder, SemanticModel};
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
fn hits_are_ranked_by_similarity_and_carry_no_ranges() {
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
    let top = all.iter().map(|h| h.hit.score).fold(f32::MIN, f32::max);
    assert!((top - 1.0).abs() < 0.02, "its own text scores ~1: {top}");
    assert!(all
        .iter()
        .all(|h| h.hit.score <= top && h.hit.ranges.is_empty()));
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
    let roles: Vec<Role> = hits(&results).into_iter().map(|(r, _)| r).collect();
    assert!(!roles.is_empty());
    assert!(
        roles.iter().all(|r| matches!(r, Role::User | Role::Agent)),
        "{roles:?}"
    );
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

impl Embedder for Watching<'_> {
    fn id(&self) -> &str {
        self.model.id()
    }

    fn embed(&self, texts: &[&str]) -> aigrep_core::Result<Vec<Vec<f32>>> {
        self.given
            .borrow_mut()
            .extend(texts.iter().map(|t| t.to_string()));
        self.model.embed(texts)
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
    let after = core.search(&semantic_query(WHY)).unwrap();
    assert!(!after
        .groups
        .iter()
        .flat_map(|g| &g.sessions)
        .any(|s| s.session.key.id == session));
    assert_eq!(core.embed_missing(&mut |_, _| {}).unwrap(), 0);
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
