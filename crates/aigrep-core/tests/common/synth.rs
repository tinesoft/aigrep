//! A generated corpus for the performance budgets: `SESSIONS` Claude Code sessions written as
//! real `.jsonl` store files, so indexing goes through the cla adapter, redaction and the writer.
//!
//! Deterministic (a fixed-seed xorshift), so every run indexes the same text. The shape aims at
//! a heavy real user: prose with a Zipf-like word mix, code blocks, tool calls with file paths and
//! long tool results, a few planted secrets, and one rare ticket id per session.
//!
//! Shared with `crates/aigrep/tests` through `#[path]`, so it uses only std and serde_json.
#![allow(dead_code)]

use std::fs;
use std::io::{BufWriter, Write};
use std::path::Path;

use serde_json::json;

/// The spec's budget is for 5,000 sessions.
pub const SESSIONS: usize = 5_000;

/// Projects the sessions are spread over.
pub const PROJECTS: usize = 60;

/// What [`generate`] wrote.
#[derive(Debug, Default, Clone, Copy)]
pub struct Corpus {
    pub sessions: usize,
    pub messages: usize,
    /// Bytes of message text (before JSON encoding).
    pub text_bytes: usize,
    pub file_bytes: u64,
}

/// The rare id planted in session `i` (`PERF-<i>`): searching it finds one session.
pub fn ticket(i: usize) -> String {
    format!("PERF-{i:05}")
}

/// A secret-looking token (fake, never a real credential) planted in some tool results.
const SECRET_EVERY: usize = 7;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    /// Index in `0..n`, skewed towards 0 (roughly Zipf).
    fn skewed(&mut self, n: usize) -> usize {
        let a = self.below(n) + 1;
        let b = self.below(a);
        b.min(n - 1)
    }
    fn chance(&mut self, one_in: usize) -> bool {
        self.below(one_in) == 0
    }
}

const WORDS: &[&str] = &[
    "the",
    "to",
    "and",
    "a",
    "of",
    "in",
    "is",
    "it",
    "that",
    "for",
    "this",
    "with",
    "we",
    "be",
    "on",
    "not",
    "can",
    "file",
    "test",
    "function",
    "error",
    "should",
    "will",
    "now",
    "change",
    "code",
    "if",
    "add",
    "use",
    "fix",
    "run",
    "build",
    "check",
    "update",
    "value",
    "return",
    "type",
    "config",
    "client",
    "server",
    "request",
    "response",
    "handler",
    "module",
    "import",
    "export",
    "string",
    "number",
    "array",
    "object",
    "struct",
    "trait",
    "impl",
    "async",
    "await",
    "promise",
    "callback",
    "query",
    "index",
    "search",
    "result",
    "results",
    "session",
    "user",
    "message",
    "token",
    "cache",
    "retry",
    "timeout",
    "backoff",
    "rate",
    "limit",
    "database",
    "schema",
    "migration",
    "table",
    "column",
    "row",
    "transaction",
    "commit",
    "branch",
    "merge",
    "rebase",
    "deploy",
    "release",
    "version",
    "dependency",
    "package",
    "workspace",
    "crate",
    "compile",
    "warning",
    "panic",
    "unwrap",
    "option",
    "lifetime",
    "borrow",
    "clone",
    "iterator",
    "closure",
    "thread",
    "channel",
    "mutex",
    "lock",
    "deadlock",
    "race",
    "memory",
    "leak",
    "stack",
    "heap",
    "pointer",
    "reference",
    "parser",
    "lexer",
    "token",
    "grammar",
    "regex",
    "pattern",
    "match",
    "fuzzy",
    "literal",
    "render",
    "layout",
    "widget",
    "terminal",
    "screen",
    "frame",
    "event",
    "keyboard",
    "mouse",
    "scroll",
    "focus",
    "modal",
    "dialog",
    "theme",
    "color",
    "style",
    "component",
    "props",
    "state",
    "hook",
    "effect",
    "reducer",
    "context",
    "provider",
    "router",
    "endpoint",
    "middleware",
    "auth",
    "login",
    "logout",
    "password",
    "permission",
    "role",
    "admin",
    "api",
    "graphql",
    "rest",
    "json",
    "yaml",
    "toml",
    "docker",
    "kubernetes",
    "pod",
    "container",
    "image",
    "volume",
    "network",
    "proxy",
    "certificate",
    "tls",
    "socket",
    "stream",
    "buffer",
    "encoding",
    "utf8",
    "unicode",
    "grapheme",
    "benchmark",
    "profile",
    "latency",
    "throughput",
    "budget",
    "performance",
    "regression",
    "flaky",
    "snapshot",
    "fixture",
    "mock",
    "stub",
    "assert",
    "expect",
    "coverage",
    "lint",
    "format",
    "clippy",
    "rustfmt",
    "eslint",
    "prettier",
    "typescript",
    "javascript",
    "python",
    "golang",
    "kotlin",
    "swift",
    "webpack",
    "vite",
    "bundle",
    "minify",
    "sourcemap",
    "debugger",
    "breakpoint",
    "trace",
    "span",
    "metric",
    "dashboard",
    "alert",
    "incident",
    "rollback",
    "hotfix",
    "refactor",
    "rename",
    "extract",
    "inline",
    "deprecate",
    "remove",
    "cleanup",
    "naming",
    "comment",
    "docs",
    "readme",
    "changelog",
];

const PATHS: &[&str] = &[
    "src/main.rs",
    "src/lib.rs",
    "src/client.rs",
    "src/server.rs",
    "src/query.rs",
    "src/index.rs",
    "src/app/mod.rs",
    "src/ui/results.rs",
    "tests/search.rs",
    "Cargo.toml",
    "package.json",
    "src/components/Button.tsx",
    "src/hooks/useAuth.ts",
    "src/api/routes.ts",
    "README.md",
    "docs/design.md",
    "migrations/0003_add_index.sql",
    "scripts/release.sh",
];

const MODELS: &[&str] = &["claude-opus-5-5", "claude-sonnet-5", "claude-haiku-5"];

/// The first `WORDS` that are function words: they take the top ranks.
const FUNCTION_WORDS: usize = 17;
/// Vocabulary size: the real words spread over it, made-up words in between.
const VOCAB: usize = 20_000;
/// Rank distance between two real (non-function) words.
const SPREAD: usize = 60;

/// A Zipf-distributed vocabulary (frequency ∝ 1/rank), so that a domain word like `deadlock`
/// is as rare as in real transcripts while `the` is everywhere.
struct Vocab {
    words: Vec<String>,
    /// Cumulative weights, for sampling by binary search.
    cumulative: Vec<f64>,
}

impl Vocab {
    fn new() -> Self {
        let mut words: Vec<Option<String>> = vec![None; VOCAB];
        for (i, w) in WORDS.iter().enumerate() {
            let rank = if i < FUNCTION_WORDS {
                i
            } else {
                FUNCTION_WORDS + (i - FUNCTION_WORDS) * SPREAD
            };
            if rank < VOCAB {
                words[rank] = Some((*w).to_string());
            }
        }
        // Made-up words from syllables, unique by construction (base-65 digits).
        const ONSETS: &[&str] = &[
            "b", "d", "f", "g", "k", "m", "n", "p", "r", "s", "t", "v", "z",
        ];
        const VOWELS: &[&str] = &["a", "e", "i", "o", "u"];
        let mut next = 65 * 65;
        let words = words
            .into_iter()
            .map(|w| {
                w.unwrap_or_else(|| {
                    let mut n = next;
                    next += 1;
                    let mut out = String::new();
                    while n > 0 {
                        let syllable = n % 65;
                        out.push_str(ONSETS[syllable / 5]);
                        out.push_str(VOWELS[syllable % 5]);
                        n /= 65;
                    }
                    out
                })
            })
            .collect();
        let mut total = 0.0;
        let cumulative = (0..VOCAB)
            .map(|r| {
                total += 1.0 / (r + 1) as f64;
                total
            })
            .collect();
        Vocab { words, cumulative }
    }

    fn word(&self, rng: &mut Rng) -> &str {
        let total = self.cumulative[VOCAB - 1];
        let u = (rng.next() >> 11) as f64 / (1u64 << 53) as f64 * total;
        let at = self.cumulative.partition_point(|c| *c < u).min(VOCAB - 1);
        &self.words[at]
    }
}

fn sentence(rng: &mut Rng, out: &mut String) {
    let vocab = vocab();
    let n = 6 + rng.below(18);
    for w in 0..n {
        if w > 0 {
            out.push(' ');
        }
        out.push_str(vocab.word(rng));
    }
    out.push_str(". ");
}

fn vocab() -> &'static Vocab {
    static VOCAB_ONCE: std::sync::OnceLock<Vocab> = std::sync::OnceLock::new();
    VOCAB_ONCE.get_or_init(Vocab::new)
}

/// One to `max` sentences.
fn prose(rng: &mut Rng, max: usize) -> String {
    let mut out = String::new();
    for _ in 0..1 + rng.below(max) {
        sentence(rng, &mut out);
    }
    out.trim_end().to_string()
}

fn code_block(rng: &mut Rng) -> String {
    let mut out = String::from("```rust\n");
    for _ in 0..3 + rng.below(12) {
        let a = vocab().word(rng).to_string();
        let b = vocab().word(rng).to_string();
        out.push_str(&format!("    let {a}_{b} = {b}.{a}()?;\n"));
    }
    out.push_str("```");
    out
}

fn tool_output(rng: &mut Rng, path: &str, i: usize) -> String {
    let mut out = String::new();
    for line in 0..5 + rng.below(80) {
        out.push_str(&format!("{path}:{}: ", line + 1));
        sentence(rng, &mut out);
        out.push('\n');
    }
    if i.is_multiple_of(SECRET_EVERY) {
        // Fake, random-looking credential: exercises the redaction rules.
        out.push_str(&format!(
            "GITHUB_TOKEN=ghp_{:036x}\n",
            rng.next() as u128 * 7919
        ));
    }
    out
}

/// Writes the corpus under `home/.claude/projects`. Sessions are dated over the year before
/// `2026-12-10` (the TUI tests' fixed clock).
pub fn generate(home: &Path) -> Corpus {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let mut corpus = Corpus::default();
    let root = home.join(".claude/projects");
    for i in 0..SESSIONS {
        let project = format!("/work/project-{:02}", rng.skewed(PROJECTS));
        let dir = root.join(project.replace('/', "-"));
        fs::create_dir_all(&dir).unwrap();
        let id = format!(
            "{i:08x}-5e55-4000-8000-{:012x}",
            rng.next() & 0xFFFF_FFFF_FFFF
        );
        let path = dir.join(format!("{id}.jsonl"));
        let mut out = BufWriter::new(fs::File::create(&path).unwrap());

        let model = MODELS[rng.skewed(MODELS.len())];
        let branch = if rng.chance(3) {
            "main".to_string()
        } else {
            format!("feat/{}", WORDS[rng.below(WORDS.len())])
        };
        // Seconds since 2025-12-10T00:00Z, spread over the year.
        let start = 1_765_324_800 + rng.below(364 * 86_400) as i64;
        let turns = 2 + rng.skewed(30);
        let mut t = start;
        let mut line = |value: serde_json::Value, out: &mut BufWriter<fs::File>| {
            let s = value.to_string();
            corpus.file_bytes += s.len() as u64 + 1;
            writeln!(out, "{s}").unwrap();
        };
        let ts = |t: i64| {
            let days = t / 86_400;
            let secs = t % 86_400;
            // Civil date from days since the epoch (Howard Hinnant's algorithm).
            let z = days + 719_468;
            let era = z / 146_097;
            let doe = z - era * 146_097;
            let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
            let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
            let mp = (5 * doy + 2) / 153;
            let d = doy - (153 * mp + 2) / 5 + 1;
            let m = if mp < 10 { mp + 3 } else { mp - 9 };
            let y = yoe + era * 400 + i64::from(m <= 2);
            format!(
                "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.000Z",
                secs / 3600,
                secs / 60 % 60,
                secs % 60
            )
        };
        for turn in 0..turns {
            let mut ask = prose(&mut rng, 4);
            if turn == 0 {
                ask = format!("{} {ask}", ticket(i));
            }
            let base = json!({
                "parentUuid": null, "isSidechain": false, "userType": "external",
                "cwd": project, "sessionId": id, "version": "2.1.341", "gitBranch": branch,
                "entrypoint": "cli",
            });
            let with = |extra: serde_json::Value| {
                let mut v = base.clone();
                for (k, x) in extra.as_object().unwrap() {
                    v[k] = x.clone();
                }
                v
            };
            corpus.messages += 1;
            corpus.text_bytes += ask.len();
            line(
                with(
                    json!({"timestamp": ts(t), "uuid": format!("u-{turn}"), "type": "user",
                    "message": {"role": "user", "content": ask}}),
                ),
                &mut out,
            );
            t += 20 + rng.below(300) as i64;

            let mut answer = prose(&mut rng, 8);
            if rng.chance(3) {
                answer.push_str("\n\n");
                answer.push_str(&code_block(&mut rng));
            }
            corpus.messages += 1;
            corpus.text_bytes += answer.len();
            let mut content = vec![json!({"type": "text", "text": answer})];
            let tool = rng.chance(2);
            let file = format!("{project}/{}", PATHS[rng.below(PATHS.len())]);
            if tool {
                content.push(json!({"type": "tool_use", "id": format!("toolu_{turn}"),
                    "name": "Read", "input": {"file_path": file}}));
            }
            line(
                with(
                    json!({"timestamp": ts(t), "uuid": format!("a-{turn}"), "type": "assistant",
                    "message": {"id": format!("msg_{turn}"), "type": "message",
                        "role": "assistant", "model": model, "content": content}}),
                ),
                &mut out,
            );
            t += 5 + rng.below(60) as i64;
            if tool {
                let result = tool_output(&mut rng, &file, i + turn);
                corpus.text_bytes += result.len();
                line(
                    with(
                        json!({"timestamp": ts(t), "uuid": format!("r-{turn}"), "type": "user",
                        "message": {"role": "user", "content": [{"type": "tool_result",
                            "tool_use_id": format!("toolu_{turn}"), "content": result}]},
                        "toolUseResult": result}),
                    ),
                    &mut out,
                );
            }
        }
        corpus.sessions += 1;
        out.flush().unwrap();
    }
    corpus
}
