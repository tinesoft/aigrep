//! The Semantic model: installing it from a local file, loading it with candle, and turning text
//! into vectors (ADR 0006).
//!
//! An installed model is a folder `<data dir>/semantic/<model id>/` holding `model.safetensors`
//! (BERT weights), `config.json` (the Hugging Face model config), `tokenizer.json` (Hugging Face
//! tokenizers format) and aigrep's `manifest.json`. Only one model is installed at a time.

use std::fs;
use std::io::Read;
use std::ops::Range;
use std::path::{Path, PathBuf};

use candle_core::{DType, Device, IndexOp, Tensor, D};
use candle_nn::VarBuilder;
use candle_transformers::models::bert::{BertModel, Config as BertConfig};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokenizers::{PaddingParams, PaddingStrategy, Tokenizer, TruncationParams};

use crate::{Env, Error, Result};

/// The weights, as Hugging Face names them.
const WEIGHTS: &str = "model.safetensors";
/// The Hugging Face model config.
const CONFIG: &str = "config.json";
/// The Hugging Face tokenizer.
const TOKENIZER: &str = "tokenizer.json";
/// What a packed model says about itself: [`ModelSpec`]. Optional in a local file.
const SPEC: &str = "aigrep-model.json";
/// aigrep's record of an installed model: [`Manifest`].
const MANIFEST: &str = "manifest.json";

/// The files a model needs, then the ones it may carry.
const REQUIRED: [&str; 3] = [WEIGHTS, CONFIG, TOKENIZER];
const OPTIONAL: [&str; 3] = [SPEC, "LICENSE", "NOTICE"];

/// Tokens a model reads by default (both pinned models read 512).
const MAX_TOKENS: usize = 512;

/// Messages embedded per committed batch, and texts per forward pass.
pub(crate) const BATCH: usize = 32;

/// Tokens two neighbouring chunks of a long message share, so that a sentence cut by a chunk
/// border is whole in one of them.
const OVERLAP: usize = 64;

/// How a model turns its token vectors into one vector per text.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Pooling {
    /// The `[CLS]` token's vector (snowflake-arctic-embed).
    #[default]
    Cls,
    /// The mean over the text's tokens (multilingual-e5).
    Mean,
}

/// What a packed model says about itself (`aigrep-model.json`). A local file without one gets
/// the defaults: id `local`, `[CLS]` pooling, no prefixes, 512 tokens.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelSpec {
    #[serde(default = "local_id")]
    pub id: String,
    /// The vector size; `None` takes the config's hidden size.
    #[serde(default)]
    pub dims: Option<usize>,
    #[serde(default = "max_tokens")]
    pub max_tokens: usize,
    #[serde(default)]
    pub pooling: Pooling,
    /// Put before a Query's text (`query: ` for e5).
    #[serde(default)]
    pub query_prefix: String,
    /// Put before each chunk of a Message's text (`passage: ` for e5).
    #[serde(default)]
    pub passage_prefix: String,
    /// The similarity a Message needs to be a Hit, for a local model aigrep doesn't know. The
    /// pinned models get theirs from aigrep's built-in manifest ([`builtin_threshold`]), so
    /// tuning it never changes their files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub threshold: Option<f32>,
}

impl Default for ModelSpec {
    fn default() -> Self {
        ModelSpec {
            id: local_id(),
            dims: None,
            max_tokens: MAX_TOKENS,
            pooling: Pooling::default(),
            query_prefix: String::new(),
            passage_prefix: String::new(),
            threshold: None,
        }
    }
}

fn local_id() -> String {
    "local".into()
}

fn max_tokens() -> usize {
    MAX_TOKENS
}

/// aigrep's record of an installed Semantic model (`manifest.json` in its folder).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    /// Tags every vector the model made: vectors of another model are never compared.
    pub id: String,
    pub dims: usize,
    pub max_tokens: usize,
    pub pooling: Pooling,
    pub query_prefix: String,
    pub passage_prefix: String,
    /// The similarity a Message needs to be a Hit, as installed: the built-in manifest's for a
    /// pinned model, else the local file's own, else `None`. See [`Manifest::threshold`].
    pub threshold: Option<f32>,
    pub files: Vec<ManifestFile>,
}

impl Manifest {
    /// The similarity a Message needs to be a Hit: this aigrep's built-in value for a pinned
    /// model (so a re-tuned threshold applies without reinstalling), else the one installed,
    /// else the default model's: a local model that names none still keeps nonsense Queries
    /// from matching everything.
    pub fn threshold(&self) -> Option<f32> {
        builtin_threshold(&self.id)
            .or(self.threshold)
            .or_else(|| Pinned::builtin().default_model().threshold)
    }

    /// How a search with this model picks and orders its Hits.
    pub fn tuning(&self) -> Tuning {
        Tuning {
            threshold: self.threshold(),
            k: RRF_K,
        }
    }
}

/// The built-in similarity threshold of the pinned model `id`; `None` for any other model.
pub fn builtin_threshold(id: &str) -> Option<f32> {
    Pinned::builtin().model(id).and_then(|m| m.threshold)
}

/// The Semantic models this aigrep version pins (`semantic-models.json`, written by
/// `tools/scripts/semantic-models.mjs`): what `aigrep index --semantic` may download, and the
/// sha256 each download must have (ADR 0004).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Pinned {
    /// The release tag the assets live under (`semantic-models-v1`).
    pub generation: String,
    /// The default model first.
    pub models: Vec<PinnedModel>,
}

/// One pinned Semantic model.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PinnedModel {
    /// `english` or `multilingual`: the id its vectors are tagged with.
    pub id: String,
    pub source: PinnedSource,
    /// The similarity a Message needs to be a Hit, tuned on the eval set.
    #[serde(default)]
    pub threshold: Option<f32>,
    /// The file to download.
    pub asset: Asset,
    /// The files inside the asset.
    pub files: Vec<ManifestFile>,
}

/// Where a pinned model comes from.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PinnedSource {
    /// The Hugging Face repository (`Snowflake/snowflake-arctic-embed-xs`).
    pub repo: String,
}

/// A downloadable model file: a tar holding the model's files.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Asset {
    pub name: String,
    pub url: String,
    /// In bytes.
    pub size: u64,
    /// Lowercase hex.
    pub sha256: String,
}

impl Asset {
    /// The host the download starts from (`github.com`), as the confirmation prompt names it.
    pub fn host(&self) -> &str {
        let rest = self.url.split_once("://").map_or(&*self.url, |(_, r)| r);
        let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
        let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
        if host.starts_with('[') {
            return host.split_inclusive(']').next().unwrap_or(host);
        }
        host.split(':').next().unwrap_or(host)
    }
}

/// The pinned models compiled into this aigrep.
const PINNED: &str = include_str!("../semantic-models.json");

/// Replaces the pinned models with the ones in this JSON file, in the same format: only for
/// tests, which serve the tiny model from a local HTTP server. Only debug builds read it, so a
/// release binary downloads nothing but the models it pins (ADR 0004).
pub const PINNED_OVERRIDE: &str = "AIGREP_SEMANTIC_MODELS";

impl Pinned {
    /// The models this aigrep version pins.
    pub fn builtin() -> &'static Pinned {
        static BUILTIN: std::sync::OnceLock<Pinned> = std::sync::OnceLock::new();
        BUILTIN.get_or_init(|| serde_json::from_str(PINNED).expect("semantic-models.json parses"))
    }

    /// The pinned models as `env` sees them: the built-in ones, unless [`PINNED_OVERRIDE`] names
    /// a file in a debug build.
    pub fn for_env(env: &Env) -> Result<Pinned> {
        let path = env.var(PINNED_OVERRIDE).filter(|_| cfg!(debug_assertions));
        let Some(path) = path else {
            return Ok(Pinned::builtin().clone());
        };
        let text = fs::read_to_string(path)?;
        serde_json::from_str(&text).map_err(|e| Error::Semantic(format!("{path}: {e}")))
    }

    /// The model `index --semantic` installs when none is named: the first one.
    pub fn default_model(&self) -> &PinnedModel {
        &self.models[0]
    }

    /// The pinned model `id`.
    pub fn model(&self, id: &str) -> Option<&PinnedModel> {
        self.models.iter().find(|m| m.id == id)
    }
}

impl PinnedModel {
    /// Whether `installed` is this model, file for file: a model with the same id but other files
    /// is an older (or newer) version.
    pub fn is_installed_as(&self, installed: &Manifest) -> bool {
        self.id == installed.id
            && self.files.iter().all(|pinned| {
                installed
                    .files
                    .iter()
                    .any(|f| f.name == pinned.name && f.sha256 == pinned.sha256)
            })
    }
}

/// The reciprocal-rank fusion constant: a Hit's score is `Σ 1 / (RRF_K + rank)` over its
/// similarity rank and its bm25 rank. Tuned on the eval set (`tests/semantic_eval.rs`).
pub const RRF_K: f32 = 60.0;

/// How a semantic search picks and orders its Hits: its knobs, tuned on the eval set.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tuning {
    /// The similarity a Message needs to be a Hit by meaning; `None` lets every Message in, up
    /// to the 200 most similar.
    pub threshold: Option<f32>,
    /// The reciprocal-rank fusion constant.
    pub k: f32,
}

/// One file of an installed model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestFile {
    pub name: String,
    pub size: u64,
    /// Lowercase hex.
    pub sha256: String,
}

/// What semantic search covers: the installed model, its Semantic coverage and its disk size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticStatus {
    /// The installed model's id.
    pub model: String,
    /// User and agent messages of visible sessions with a vector from this model.
    pub embedded: usize,
    /// User and agent messages of visible sessions.
    pub total: usize,
    /// The model's files plus its vectors, in bytes.
    pub bytes: u64,
}

impl SemanticStatus {
    /// Semantic coverage, from 0 to 1: `embedded / total`, and 1 when there is nothing to embed.
    pub fn coverage(&self) -> f64 {
        if self.total == 0 {
            1.0
        } else {
            self.embedded as f64 / self.total as f64
        }
    }

    /// Whether aigrep is still catching up: Semantic coverage below 100%.
    pub fn is_catching_up(&self) -> bool {
        self.coverage() < 1.0
    }
}

/// The installed model's manifest, or `None` when semantic search is off.
pub fn installed(env: &Env) -> Result<Option<Manifest>> {
    Ok(installed_dir(env)?.map(|(_, manifest)| manifest))
}

/// The installed model's folder and manifest.
fn installed_dir(env: &Env) -> Result<Option<(PathBuf, Manifest)>> {
    let root = env.semantic_dir();
    let entries = match fs::read_dir(&root) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    for entry in entries {
        let dir = entry?.path();
        if is_staging(&dir) {
            continue;
        }
        if let Ok(text) = fs::read_to_string(dir.join(MANIFEST)) {
            if let Ok(manifest) = serde_json::from_str::<Manifest>(&text) {
                return Ok(Some((dir, manifest)));
            }
        }
    }
    Ok(None)
}

/// Installs the model in `source` (a tar file, or a folder, holding `model.safetensors`,
/// `config.json`, `tokenizer.json` and optionally `aigrep-model.json`, `LICENSE`, `NOTICE`) as
/// the one Semantic model, after checking that it loads and embeds. Nothing is kept when it
/// doesn't; on success the model installed before is removed.
pub fn install(env: &Env, source: &Path) -> Result<Manifest> {
    install_checked(env, source, None)
}

/// [`install`], refusing (and keeping nothing, the model installed before included) when
/// `source` holds a model whose id isn't `id`: a pinned model's download.
pub fn install_as(env: &Env, source: &Path, id: &str) -> Result<Manifest> {
    install_checked(env, source, Some(id))
}

fn install_checked(env: &Env, source: &Path, expected: Option<&str>) -> Result<Manifest> {
    let root = env.semantic_dir();
    fs::create_dir_all(&root)?;
    let staging = tempfile::Builder::new().prefix(STAGING).tempdir_in(&root)?;
    if source.is_dir() {
        for name in REQUIRED.iter().chain(&OPTIONAL) {
            let from = source.join(name);
            if from.is_file() {
                fs::copy(&from, staging.path().join(name))?;
            }
        }
    } else {
        unpack(source, staging.path())?;
    }
    for name in REQUIRED {
        if !staging.path().join(name).is_file() {
            return Err(Error::Semantic(format!(
                "{} holds no {name}",
                source.display()
            )));
        }
    }
    let spec: ModelSpec = match fs::read_to_string(staging.path().join(SPEC)) {
        Ok(text) => {
            serde_json::from_str(&text).map_err(|e| Error::Semantic(format!("{SPEC}: {e}")))?
        }
        Err(_) => ModelSpec::default(),
    };
    if spec.id.is_empty()
        || !spec
            .id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        || spec.id.starts_with('.')
    {
        return Err(Error::Semantic(format!(
            "bad Semantic model id `{}`",
            spec.id
        )));
    }
    if let Some(expected) = expected.filter(|e| *e != spec.id) {
        return Err(Error::Semantic(format!(
            "the file holds the Semantic model `{}`, not `{expected}`: nothing kept",
            spec.id
        )));
    }
    let mut files = vec![];
    for name in REQUIRED.iter().chain(&OPTIONAL) {
        let path = staging.path().join(name);
        if path.is_file() {
            files.push(ManifestFile {
                name: (*name).into(),
                size: fs::metadata(&path)?.len(),
                sha256: sha256(&path)?,
            });
        }
    }
    let mut manifest = Manifest {
        id: spec.id.clone(),
        dims: 0,
        max_tokens: spec.max_tokens,
        pooling: spec.pooling,
        query_prefix: spec.query_prefix.clone(),
        passage_prefix: spec.passage_prefix.clone(),
        threshold: builtin_threshold(&spec.id).or(spec.threshold),
        files,
    };
    // The model must load and embed before it replaces anything.
    let model = SemanticModel::load_from(staging.path(), manifest.clone())?;
    let dims = model.embed(&["aigrep"])?[0].len();
    if spec.dims.is_some_and(|d| d != dims) {
        return Err(Error::Semantic(format!(
            "{SPEC} says {} dimensions, the Semantic model gives {dims}",
            spec.dims.unwrap_or_default()
        )));
    }
    manifest.dims = dims;
    drop(model);
    fs::write(
        staging.path().join(MANIFEST),
        serde_json::to_string_pretty(&manifest).expect("a manifest serialises"),
    )?;
    remove(env)?;
    fs::rename(staging.keep(), root.join(&manifest.id))?;
    Ok(manifest)
}

/// Removes the installed model, if any (not its vectors: they go when another model embeds).
fn remove(env: &Env) -> Result<()> {
    while let Some((dir, _)) = installed_dir(env)? {
        fs::remove_dir_all(dir)?;
    }
    Ok(())
}

/// Folders being installed start with this; they are never the installed model.
const STAGING: &str = ".install-";

fn is_staging(dir: &Path) -> bool {
    dir.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.starts_with('.'))
}

/// Copies the known flat entries of the tar file at `source` into `into`; ignores the rest.
fn unpack(source: &Path, into: &Path) -> Result<()> {
    let file = fs::File::open(source)?;
    let mut archive = tar::Archive::new(file);
    let entries = archive
        .entries()
        .map_err(|e| Error::Semantic(format!("{}: {e}", source.display())))?;
    for entry in entries {
        let mut entry = entry.map_err(|e| Error::Semantic(format!("{}: {e}", source.display())))?;
        let path = entry.path().map_err(|e| Error::Semantic(e.to_string()))?;
        let name = path.to_string_lossy().trim_start_matches("./").to_owned();
        if !entry.header().entry_type().is_file()
            || !REQUIRED.iter().chain(&OPTIONAL).any(|n| *n == name)
        {
            continue;
        }
        let mut out = fs::File::create(into.join(&name))?;
        std::io::copy(&mut entry, &mut out)?;
    }
    Ok(())
}

/// Removes the Semantic model folder with everything in it (the model, unfinished installs).
pub(crate) fn remove_all(env: &Env) -> Result<()> {
    match fs::remove_dir_all(env.semantic_dir()) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

/// The lowercase hex sha256 of the file at `path`.
pub fn sha256(path: &Path) -> Result<String> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0; 1 << 16];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// Turns texts into vectors. [`SemanticModel`] is the one aigrep uses; anything that wraps it
/// (a test watching what the model is given) can stand in for it.
pub trait Vectorizer {
    /// The model id the vectors are tagged with.
    fn id(&self) -> &str;
    /// One L2-normalised vector per text, from its first tokens only (the model's limit). The
    /// texts are embedded as given: prefixes are the caller's.
    fn embed(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>>;
    /// Byte ranges of `text` that together cover it, each short enough for the model once the
    /// passage prefix is put before it; neighbours overlap. A text within the model's limit is
    /// one chunk. By default, the whole text.
    fn chunks(&self, text: &str) -> Result<Vec<Range<usize>>> {
        Ok(std::iter::once(0..text.len()).collect())
    }
    /// Put before a Query's text before it is embedded.
    fn query_prefix(&self) -> &str {
        ""
    }
    /// Put before each chunk of a Message's text before it is embedded.
    fn passage_prefix(&self) -> &str {
        ""
    }
}

/// A loaded Semantic model: BERT on candle's CPU backend, with its tokenizer.
pub struct SemanticModel {
    manifest: Manifest,
    model: BertModel,
    tokenizer: Tokenizer,
    /// The tokenizer without truncation or padding, to cut long texts into chunks.
    chunker: Tokenizer,
    /// The tokens of text a chunk holds: the model's limit less the special tokens and the
    /// passage prefix.
    window: usize,
    /// The last Query embedded and its vector: re-sorting or regrouping results runs the same
    /// Query again.
    last_query: std::sync::Mutex<Option<(String, Vec<f32>)>>,
}

impl std::fmt::Debug for SemanticModel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SemanticModel")
            .field("manifest", &self.manifest)
            .finish_non_exhaustive()
    }
}

impl SemanticModel {
    /// Loads the installed model; `None` when semantic search is off.
    pub fn installed(env: &Env) -> Result<Option<SemanticModel>> {
        match installed_dir(env)? {
            Some((dir, manifest)) => Ok(Some(SemanticModel::load_from(&dir, manifest)?)),
            None => Ok(None),
        }
    }

    fn load_from(dir: &Path, manifest: Manifest) -> Result<SemanticModel> {
        let bad = |what: &str, e: &dyn std::fmt::Display| Error::Semantic(format!("{what}: {e}"));
        let config: BertConfig = serde_json::from_str(&fs::read_to_string(dir.join(CONFIG))?)
            .map_err(|e| bad(CONFIG, &e))?;
        let weights = fs::read(dir.join(WEIGHTS))?;
        let vb = VarBuilder::from_buffered_safetensors(weights, DType::F32, &Device::Cpu)
            .map_err(|e| bad(WEIGHTS, &e))?;
        let model = BertModel::load(vb, &config).map_err(|e| bad(WEIGHTS, &e))?;
        let mut tokenizer =
            Tokenizer::from_file(dir.join(TOKENIZER)).map_err(|e| bad(TOKENIZER, &e))?;
        let mut chunker = tokenizer.clone();
        chunker
            .with_truncation(None)
            .map_err(|e| bad(TOKENIZER, &e))?;
        chunker.with_padding(None);
        let count = |text: &str, special: bool| {
            chunker
                .encode(text, special)
                .map(|e| e.len())
                .map_err(|e| bad(TOKENIZER, &e))
        };
        let max_length = manifest.max_tokens.min(config.max_position_embeddings);
        let window = max_length
            .saturating_sub(count("", true)?)
            .saturating_sub(count(&manifest.passage_prefix, false)?)
            .max(1);
        tokenizer
            .with_truncation(Some(TruncationParams {
                max_length,
                ..Default::default()
            }))
            .map_err(|e| bad(TOKENIZER, &e))?;
        let pad_id = config.pad_token_id as u32;
        let pad_token = tokenizer
            .id_to_token(pad_id)
            .unwrap_or_else(|| "[PAD]".into());
        tokenizer.with_padding(Some(PaddingParams {
            strategy: PaddingStrategy::BatchLongest,
            pad_id,
            pad_token,
            ..Default::default()
        }));
        Ok(SemanticModel {
            manifest,
            model,
            tokenizer,
            chunker,
            window,
            last_query: Default::default(),
        })
    }

    /// The vector of a Query's free text, with the model's query prefix.
    pub fn embed_query(&self, text: &str) -> Result<Vec<f32>> {
        let mut last = self.last_query.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, vector)) = last.as_ref().filter(|(t, _)| t == text) {
            return Ok(vector.clone());
        }
        let prefixed = format!("{}{text}", self.query_prefix());
        let vector = self
            .embed(&[&prefixed])?
            .pop()
            .ok_or_else(|| Error::Semantic("the Semantic model gave no vector".into()))?;
        *last = Some((text.to_owned(), vector.clone()));
        Ok(vector)
    }

    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    fn forward(&self, texts: &[&str]) -> candle_core::Result<Vec<Vec<f32>>> {
        let encodings = self
            .tokenizer
            .encode_batch(texts.to_vec(), true)
            .map_err(candle_core::Error::msg)?;
        let device = &self.model.device;
        let ids: Vec<Tensor> = encodings
            .iter()
            .map(|e| Tensor::new(e.get_ids(), device))
            .collect::<candle_core::Result<_>>()?;
        let mask: Vec<Tensor> = encodings
            .iter()
            .map(|e| Tensor::new(e.get_attention_mask(), device))
            .collect::<candle_core::Result<_>>()?;
        let ids = Tensor::stack(&ids, 0)?;
        let mask = Tensor::stack(&mask, 0)?;
        let types = ids.zeros_like()?;
        let out = self.model.forward(&ids, &types, Some(&mask))?;
        let pooled = match self.manifest.pooling {
            Pooling::Cls => out.i((.., 0))?,
            Pooling::Mean => {
                let mask = mask.to_dtype(DType::F32)?.unsqueeze(2)?;
                let sum = out.broadcast_mul(&mask)?.sum(1)?;
                sum.broadcast_div(&mask.sum(1)?)?
            }
        };
        let norm = pooled.sqr()?.sum_keepdim(D::Minus1)?.sqrt()?;
        pooled.broadcast_div(&norm)?.to_vec2()
    }
}

impl Vectorizer for SemanticModel {
    fn id(&self) -> &str {
        &self.manifest.id
    }

    fn embed(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>> {
        if texts.is_empty() {
            return Ok(vec![]);
        }
        self.forward(texts)
            .map_err(|e| Error::Semantic(format!("embedding failed: {e}")))
    }

    fn chunks(&self, text: &str) -> Result<Vec<Range<usize>>> {
        let encoding = self
            .chunker
            .encode(text, false)
            .map_err(|e| Error::Semantic(format!("tokenizing failed: {e}")))?;
        Ok(chunk_ranges(
            text,
            encoding.get_offsets(),
            self.window,
            OVERLAP.min(self.window / 4),
        ))
    }

    fn query_prefix(&self) -> &str {
        &self.manifest.query_prefix
    }

    fn passage_prefix(&self) -> &str {
        &self.manifest.passage_prefix
    }
}

/// Cuts `text`, whose tokens span the byte `offsets`, into ranges of at most `window` tokens,
/// each sharing `overlap` tokens with the next. The first starts at 0 and the last ends at the
/// end of the text, so nothing between tokens is lost either.
fn chunk_ranges(
    text: &str,
    offsets: &[(usize, usize)],
    window: usize,
    overlap: usize,
) -> Vec<Range<usize>> {
    let n = offsets.len();
    if n <= window {
        return std::iter::once(0..text.len()).collect();
    }
    let floor = |mut i: usize| {
        while !text.is_char_boundary(i) {
            i -= 1;
        }
        i
    };
    let ceil = |mut i: usize| {
        while !text.is_char_boundary(i) {
            i += 1;
        }
        i
    };
    let step = window - overlap;
    let mut out = vec![];
    let mut first = 0;
    loop {
        let last = (first + window).min(n);
        let start = if first == 0 {
            0
        } else {
            floor(offsets[first].0)
        };
        let end = if last == n {
            text.len()
        } else {
            ceil(offsets[last - 1].1)
        };
        out.push(start..end);
        if last == n {
            return out;
        }
        first += step;
    }
}

/// An int8 vector: each value is `q * scale`.
pub(crate) fn quantize(v: &[f32]) -> (f32, Vec<u8>) {
    let max = v.iter().fold(0f32, |m, x| m.max(x.abs()));
    let scale = if max > 0.0 { max / 127.0 } else { 1.0 };
    let q = v
        .iter()
        .map(|x| (x / scale).round().clamp(-127.0, 127.0) as i8 as u8)
        .collect();
    (scale, q)
}

/// The dot product of a float vector with an int8 one: their cosine similarity, both being
/// normalised.
pub(crate) fn similarity(query: &[f32], scale: f32, q: &[u8]) -> f32 {
    let dot: f32 = query
        .iter()
        .zip(q)
        .map(|(a, &b)| a * f32::from(b as i8))
        .sum();
    dot * scale
}
