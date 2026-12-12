//! Redaction: every rule hides a secret it should hide and leaves a lookalike alone.
//!
//! Fake secrets are assembled at run time from a seeded generator, so this file holds no
//! literal that a secret scanner would flag.

use aigrep_core::redact;

const MARK: &str = "…████████";

/// Deterministic pseudo-random string over `alphabet` (xorshift; not a real secret).
fn rand(seed: u64, len: usize, alphabet: &str) -> String {
    let chars: Vec<char> = alphabet.chars().collect();
    let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    (0..len)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            chars[(x % chars.len() as u64) as usize]
        })
        .collect()
}

const ALNUM: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
const LOWER_ALNUM: &str = "abcdefghijklmnopqrstuvwxyz0123456789";
const HEX: &str = "0123456789abcdef";
const B32: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
const B64: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Asserts `secret` is gone from the redacted text and replaced by `<keep>…████████`.
#[track_caller]
fn hides(context: &str, secret: &str, keep: &str) {
    let text = context.replace("{}", secret);
    let out = redact(&text);
    assert!(!out.contains(secret), "secret survived in {out:?}");
    let keep = if keep.is_empty() { "xxx" } else { keep };
    let marker = format!("{keep}{MARK}");
    assert_eq!(out, context.replace("{}", &marker), "from {text:?}");
}

#[track_caller]
fn keeps(text: &str) {
    assert_eq!(redact(text), text);
}

// A. AI vendors

#[test]
fn anthropic_keys_keep_the_sk_ant_prefix() {
    let key = format!("sk-ant-api03-{}", rand(1, 93, ALNUM));
    hides("export ANTHROPIC_API_KEY={}", &key, "sk-ant-");
    // Claude Code OAuth tokens share the family.
    let oauth = format!("sk-ant-oat01-{}", rand(2, 80, ALNUM));
    hides("token {} here", &oauth, "sk-ant-");
    keeps("the sk-ant- prefix marks Anthropic keys");
}

#[test]
fn openai_keys_keep_the_sk_prefix() {
    hides("key: {}", &format!("sk-proj-{}", rand(3, 48, ALNUM)), "sk-");
    let legacy = format!("sk-{}T3BlbkFJ{}", rand(4, 20, ALNUM), rand(5, 20, ALNUM));
    hides("use {} now", &legacy, "sk-");
    keeps("run sk-proj-setup to configure the project");
}

#[test]
fn openrouter_keys_are_hidden() {
    hides("{}", &format!("sk-or-v1-{}", rand(6, 64, HEX)), "sk-");
    keeps("sk-or-v1-short");
}

#[test]
fn other_sk_keys_need_entropy() {
    hides(
        "DEEPSEEK={}",
        &format!("sk-{}", rand(7, 32, LOWER_ALNUM)),
        "sk-",
    );
    keeps("see sk-aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa for the layout");
    keeps("class sk-learn-gradient-boosting-classifier-module-x");
}

#[test]
fn xai_groq_perplexity_keys_are_hidden() {
    hides("{}", &format!("xai-{}", rand(8, 80, ALNUM)), "xai-");
    hides("{}", &format!("gsk_{}", rand(9, 52, ALNUM)), "gsk_");
    hides("{}", &format!("pplx-{}", rand(10, 48, ALNUM)), "pplx-");
    keeps("xai-sdk gsk_short pplx-api docs");
}

#[test]
fn huggingface_tokens_are_hidden() {
    hides("{}", &format!("hf_{}", rand(11, 34, ALNUM)), "hf_");
    hides(
        "{}",
        &format!("api_org_{}", rand(12, 34, ALNUM)),
        "api_org_",
    );
    keeps("the hf_hub_download helper");
}

#[test]
fn google_api_keys_are_hidden() {
    hides("GEMINI {}", &format!("AIza{}", rand(13, 35, ALNUM)), "AIza");
    keeps("AIzaShort is not a key");
}

// B. Code hosts and package registries

#[test]
fn github_tokens_are_hidden() {
    hides("{}", &format!("ghp_{}", rand(14, 36, ALNUM)), "ghp_");
    hides("{}", &format!("ghs_{}", rand(15, 36, ALNUM)), "ghs_");
    hides(
        "{}",
        &format!("github_pat_{}", rand(16, 82, ALNUM)),
        "github_pat_",
    );
    keeps("ghp_ tokens and github_pat_ tokens start like this");
}

#[test]
fn gitlab_npm_pypi_tokens_are_hidden() {
    hides("{}", &format!("glpat-{}", rand(17, 20, ALNUM)), "glpat-");
    hides("{}", &format!("npm_{}", rand(18, 36, ALNUM)), "npm_");
    hides(
        "{}",
        &format!("pypi-AgEIcHlwaS5vcmc{}", rand(19, 60, ALNUM)),
        "pypi-",
    );
    keeps("glpat-short npm_install pypi-AgEIcHlwaS5vcmc");
}

#[test]
fn npmrc_auth_tokens_are_hidden() {
    let tok = rand(20, 36, LOWER_ALNUM);
    hides("//registry.npmjs.org/:_authToken={}", &tok, "");
    keeps("//registry.npmjs.org/:_authToken=${NPM_TOKEN}");
}

// C. Cloud

#[test]
fn aws_access_key_ids_are_hidden_except_the_documented_example() {
    hides("{}", &format!("AKIA{}", rand(21, 16, B32)), "AKIA");
    hides("{}", &format!("ASIA{}", rand(22, 16, B32)), "ASIA");
    keeps("aws_access_key_id = AKIAIOSFODNN7EXAMPLE");
    // AIDA ids name a user; they are not secrets.
    keeps("AIDAJQABLZS4A3QDU576Q");
}

#[test]
fn aws_secret_keys_are_hidden_except_the_documented_example() {
    let secret = format!("{}x", rand(23, 39, B64));
    hides("aws_secret_access_key = {}", &secret, "");
    keeps("aws_secret_access_key = wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY");
}

#[test]
fn azure_and_digitalocean_keys_are_hidden() {
    let account = format!("{}==", rand(24, 86, B64));
    hides(
        "DefaultEndpointsProtocol=https;AccountKey={};",
        &account,
        "",
    );
    hides("{}", &format!("dop_v1_{}", rand(25, 64, HEX)), "dop_v1_");
    keeps("AccountKey=short; dop_v1_abc");
}

// D. SaaS

#[test]
fn slack_tokens_and_webhooks_are_hidden() {
    hides(
        "{}",
        &format!(
            "xoxb-{}-{}",
            rand(26, 12, "0123456789"),
            rand(27, 24, ALNUM)
        ),
        "xoxb-",
    );
    hides(
        "{}",
        &format!(
            "xapp-1-A{}-{}-{}",
            rand(28, 10, B32),
            rand(29, 13, "0123456789"),
            rand(30, 64, HEX)
        ),
        "xapp-",
    );
    hides(
        "POST https://{}",
        &format!("hooks.slack.com/services/{}", rand(31, 44, ALNUM)),
        "hooks.slack.com/",
    );
    keeps("xoxb- tokens and hooks.slack.com/services/ urls");
}

#[test]
fn stripe_secret_keys_are_hidden_but_publishable_keys_are_not() {
    hides(
        "{}",
        &format!("sk_live_{}", rand(32, 24, ALNUM)),
        "sk_live_",
    );
    hides(
        "{}",
        &format!("rk_test_{}", rand(33, 24, ALNUM)),
        "rk_test_",
    );
    keeps(&format!("pk_live_{}", rand(34, 24, ALNUM)));
}

#[test]
fn sendgrid_keys_are_hidden() {
    let key = format!("SG.{}.{}", rand(35, 22, ALNUM), rand(36, 43, ALNUM));
    hides("{}", &key, "SG.");
    keeps("SG.short.value");
}

#[test]
fn twilio_keys_need_twilio_nearby_so_md5_digests_survive() {
    let key = format!("SK{}", rand(37, 32, HEX));
    hides("twilio api key {}", &key, "SK");
    keeps(&format!("digest SK{}", rand(38, 32, HEX)));
}

// E. Structural and generic

#[test]
fn private_keys_are_hidden_after_the_header() {
    let body = rand(39, 120, B64);
    let pem = format!("{body}\n-----END RSA PRIVATE KEY-----");
    hides("-----BEGIN RSA PRIVATE KEY-----\n{}\nrest", &pem, "");
    // JSON-escaped, truncated: hide to the end of the message.
    let cut = rand(40, 80, B64);
    hides(
        "\"private_key\": \"-----BEGIN PRIVATE KEY-----\\n{}",
        &cut,
        "",
    );
    keeps("-----BEGIN PUBLIC KEY-----\nMIIBIjAN\n-----END PUBLIC KEY-----");
}

#[test]
fn age_keys_are_hidden() {
    hides(
        "{}",
        &format!(
            "AGE-SECRET-KEY-1{}",
            rand(41, 58, "QPZRY9X8GF2TVDW0S3JN54KHCE6MUA7L")
        ),
        "AGE-SECRET-KEY-1",
    );
    keeps("AGE-SECRET-KEY-1 is the prefix");
}

#[test]
fn jwts_are_hidden_even_samples() {
    let jwt = format!(
        "eyJ{}.eyJ{}.{}",
        rand(42, 20, ALNUM),
        rand(43, 40, ALNUM),
        rand(44, 43, ALNUM)
    );
    hides("Bearer-less {}", &jwt, "eyJ");
    keeps("they keyed eyJ into the docs");
}

#[test]
fn url_passwords_are_hidden_but_placeholders_are_not() {
    hides("postgres://admin:{}@db:5432/app", &rand(45, 16, ALNUM), "");
    keeps("postgres://admin:password@localhost/app");
    keeps("see http://example.com:8080/path");
}

#[test]
fn bearer_tokens_are_hidden() {
    hides(
        "curl -H 'Authorization: Bearer {}' https://api",
        &rand(46, 40, ALNUM),
        "",
    );
    keeps("Authorization: Bearer $TOKEN");
}

#[test]
fn generic_assignments_are_hidden_when_random() {
    hides("DATABASE_PASSWORD={}", &rand(47, 24, ALNUM), "");
    hides("\"client_secret\": \"{}\"", &rand(48, 32, ALNUM), "");
    // dotenv-style names lower the entropy bar from 3.5 to 3.0 bits/char.
    hides("export SERVICE_TOKEN={}", "a1b2a1b2c3d4c3d4", "");
    keeps("service_token: a1b2a1b2c3d4c3d4");
}

#[test]
fn generic_assignments_skip_hashes_ids_placeholders_and_counts() {
    keeps("max_tokens: 4096");
    keeps("token: ${{ secrets.NPM_TOKEN }}");
    keeps("api_key = getApiKeyFromEnvironment");
    keeps("API_KEY=your_api_key_here");
    keeps("SECRET_KEY=changeme-please-1234");
    keeps("tokenizer_path = /models/tokenizer-v2.json");
    keeps("password: <your password>");
    keeps("csrf_token = 9f8e7d6c5b4a39281706f5e4d3c2b1a0");
    keeps("session_id = 123e4567-e89b-12d3-a456-426614174000");
    keeps("commit 3f9a2c1e8b7d6f5a4c3b2a1f0e9d8c7b6a5f4e3d");
    keeps("sha256: e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
}

#[test]
fn a_specific_vendor_rule_wins_over_the_generic_assignment() {
    let key = format!("sk-ant-api03-{}", rand(49, 93, ALNUM));
    hides("ANTHROPIC_API_KEY={}", &key, "sk-ant-");
}

#[test]
fn redaction_is_idempotent() {
    let text = format!(
        "API_KEY={} and ghp_{} and pw=postgres://u:{}@h",
        rand(50, 24, ALNUM),
        rand(51, 36, ALNUM),
        rand(52, 16, ALNUM)
    );
    let once = redact(&text);
    assert_ne!(once, text);
    assert_eq!(redact(&once), once);
}

#[test]
fn text_without_secrets_is_unchanged() {
    keeps("Why does the API client keep failing with a Rate Limit error?");
    keeps("");
    keeps("ключ = значение, 日本語のテキスト");
}

#[test]
fn secrets_are_the_ranges_redaction_replaces() {
    let token = "ghp_eJGSSuZoaI0pNbmzNeN6vtVu8JfWJ7pq3wET";
    let text = format!("export GITHUB_TOKEN={token} and more");
    let ranges = aigrep_core::secrets(&text);
    assert_eq!(ranges.len(), 1);
    assert_eq!(&text[ranges[0].clone()], token);
    assert!(aigrep_core::secrets("nothing to see").is_empty());
}
