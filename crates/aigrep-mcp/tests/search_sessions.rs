//! `search_sessions`: the TUI's `Query` (free text plus Facets) as a tool, giving ranked
//! Sessions with their best Hits and a resume command each.

mod common;

use common::{Fixture, TestClock, TestServer};
use serde_json::{json, Value};

const S1: &str = "11111111-1111-4111-8111-111111111111";
const S2: &str = "22222222-2222-4222-8222-222222222222";

fn ids(out: &common::Output) -> Vec<String> {
    out.structured["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["session"].as_str().unwrap().to_string())
        .collect()
}

#[tokio::test]
async fn search_sessions_is_a_read_only_tool_with_an_input_and_output_schema() {
    let h = TestServer::on(Fixture::of(&["cla"])).await;
    let tool = h.tool("search_sessions").await;

    let a = tool.annotations.expect("annotations");
    assert_eq!(a.read_only_hint, Some(true));
    assert_eq!(a.destructive_hint, Some(false));
    assert_eq!(a.idempotent_hint, Some(true));
    assert_eq!(a.open_world_hint, Some(false));
    let input = &tool.input_schema;
    assert_eq!(input.get("required"), None, "every input is optional");
    let props = &input["properties"];
    for key in [
        "text",
        "mode",
        "harness",
        "role",
        "after",
        "before",
        "project",
        "branch",
        "model",
        "removed",
        "sort",
        "limit",
        "offset",
        "hitsPerSession",
    ] {
        assert!(props.get(key).is_some(), "no `{key}` in {props:#}");
    }
    assert_eq!(props["limit"]["default"], 10);
    assert_eq!(props["limit"]["maximum"], 50);
    assert_eq!(props["hitsPerSession"]["default"], 3);
    assert_eq!(props["hitsPerSession"]["maximum"], 10);
    assert!(tool.output_schema.is_some());
}

#[tokio::test]
async fn a_search_gives_ranked_sessions_with_their_best_hits_and_resume_commands() {
    let h = TestServer::on(Fixture::of(&["cla"])).await;
    let out = h
        .call_ok("search_sessions", json!({ "text": "rate limit" }))
        .await;

    let s = &out.structured;
    assert!(s["indexedAt"].is_string(), "{s:#}");
    assert_eq!(s["indexing"], false);
    assert_eq!(s["total"], 3, "{s:#}");
    assert_eq!(s["offset"], 0);
    assert_eq!(s["truncated"], false);
    assert_eq!(
        ids(&out),
        [
            format!("cla:{S1}"),
            "cla:agent-a1b2c3".to_string(),
            format!("cla:{S2}")
        ]
    );

    let best = &s["sessions"][0];
    assert_eq!(best["project"], "/tmp/demo");
    assert_eq!(best["resume"], format!("claude --resume {S1}"));
    assert_eq!(best["relevance"], 1.0);
    assert_eq!(best["hitCount"], 3, "{best:#}");
    let hits = best["hits"].as_array().unwrap();
    assert_eq!(hits.len(), 3, "hitsPerSession defaults to 3");
    let first = &hits[0];
    assert_eq!(first["msgIdx"], 0);
    assert_eq!(first["role"], "user");
    assert_eq!(first["ts"], "2026-11-02T14:03:00Z");
    assert_eq!(first["model"], Value::Null);
    assert_eq!(
        first["text"],
        "Why does the API client keep failing with a Rate Limit error?"
    );
    assert_eq!(first["ranges"], json!([[44, 48], [49, 54]]));
    let relevance = s["sessions"][2]["relevance"].as_f64().unwrap();
    assert!(0.0 < relevance && relevance < 1.0, "{relevance}");
    assert_eq!(
        relevance,
        (relevance * 1000.0).round() / 1000.0,
        "3 decimals"
    );
    let subagent = &s["sessions"][1];
    assert_eq!(subagent["resume"], format!("claude --resume {S1}"));

    insta::assert_snapshot!(out.text);
}

#[tokio::test]
async fn every_filter_narrows_the_search_and_they_combine_with_and() {
    let h = TestServer::on(Fixture::of(&["cla", "cln"])).await;
    let search = |args: Value| async { ids(&h.call_ok("search_sessions", args).await) };
    let s1 = format!("cla:{S1}");
    let s2 = format!("cla:{S2}");
    let sub = "cla:agent-a1b2c3".to_string();

    let everywhere = search(json!({ "text": "rate limit", "limit": 50 })).await;
    assert!(
        everywhere.iter().any(|id| id.starts_with("cln:")),
        "{everywhere:?}"
    );
    assert_eq!(
        search(json!({ "text": "rate limit", "harness": ["cla"] })).await,
        [s1.clone(), sub.clone(), s2.clone()]
    );
    assert_eq!(
        search(json!({ "text": "rate limit", "harness": ["CLA"], "role": ["agent"] })).await,
        [s1.clone(), s2.clone()]
    );
    assert_eq!(
        search(json!({ "text": "rate limit", "harness": ["cla"], "after": "2026-11-01" })).await,
        [s1.clone(), sub.clone()]
    );
    assert_eq!(
        search(json!({ "text": "rate limit", "harness": ["cla"], "before": "2026-11-01" })).await,
        [s2.as_str()]
    );
    assert_eq!(
        search(json!({ "text": "rate limit", "harness": ["cla"], "project": "/tmp/gone" })).await,
        [s2.as_str()]
    );
    assert_eq!(
        search(json!({ "text": "rate limit", "harness": ["cla"], "branch": "feature/" })).await,
        [s2.as_str()]
    );
    assert_eq!(
        search(json!({ "text": "rate limit", "harness": ["cla"], "model": "opus" })).await,
        [s1.as_str()]
    );
    assert_eq!(
        search(json!({ "text": "rate limit", "harness": ["cla"], "sort": "oldest" })).await,
        [s2.clone(), sub.clone(), s1.clone()]
    );
    assert_eq!(
        search(json!({ "text": "rate.*limit|limit.*rate", "mode": "regex", "harness": ["cla"], "role": ["agent"] }))
            .await,
        [s1.clone(), s2.clone()]
    );
    assert_eq!(
        search(json!({ "text": "rtlmt", "mode": "fuzzy", "harness": ["cla"], "role": ["agent"] }))
            .await,
        [s1.clone(), s2.clone()]
    );
}

#[tokio::test]
async fn project_dot_is_the_servers_current_directory() {
    let mut h = TestServer::connect_with(
        Fixture::of(&["cla"]),
        TestClock::new(),
        "test-client",
        |env| env.with_cwd("/tmp/gone".into()),
    )
    .await;
    h.wait_for_startup_rescan().await;

    let out = h
        .call_ok(
            "search_sessions",
            json!({ "text": "rate limit", "project": "." }),
        )
        .await;
    assert_eq!(ids(&out), [format!("cla:{S2}")]);
    let out = h
        .call_ok(
            "search_sessions",
            json!({ "text": "rate limit", "project": "../demo" }),
        )
        .await;
    assert_eq!(out.structured["total"], 2);
}

#[tokio::test]
async fn without_after_or_before_the_configured_default_range_applies() {
    let fixture = Fixture::of(&["cla"]);
    // The fixture's Sessions are from October and November 2026: over 30 days ago.
    fixture.write_config("[search]\nafter = \"30d\"\n");
    let h = TestServer::on(fixture).await;

    let out = h
        .call_ok("search_sessions", json!({ "text": "rate limit" }))
        .await;
    assert_eq!(out.structured["total"], 0);
    assert_eq!(out.text, "No Session matches.");
    let out = h
        .call_ok(
            "search_sessions",
            json!({ "text": "rate limit", "after": "2026-01-01" }),
        )
        .await;
    assert_eq!(out.structured["total"], 3);
    let out = h
        .call_ok(
            "search_sessions",
            json!({ "text": "rate limit", "before": "1d" }),
        )
        .await;
    assert_eq!(out.structured["total"], 3);
}

#[tokio::test]
async fn no_text_lists_sessions_without_hits() {
    let h = TestServer::on(Fixture::of(&["cla"])).await;
    let out = h
        .call_ok("search_sessions", json!({ "sort": "newest", "limit": 50 }))
        .await;
    let first = &out.structured["sessions"][0];
    assert_eq!(first["session"], format!("cla:{S1}"));
    assert_eq!(first["hitCount"], 0);
    assert_eq!(first["hits"], json!([]));
    assert!(!out.text.contains(" hit"), "{}", out.text);
}

/// The cla fixture plus `n` copies of S1, the k-th dated k days after it.
fn with_copies(n: usize) -> Fixture {
    let fixture = Fixture::of(&["cla"]);
    let dir = fixture.home.path().join(".claude/projects/-tmp-demo");
    let day = chrono::NaiveDate::from_ymd_opt(2026, 11, 2).unwrap();
    let original = std::fs::read_to_string(dir.join(format!("{S1}.jsonl"))).unwrap();
    for k in 1..=n {
        let id = format!("c0c0c0c0-c0c0-4c0c-8c0c-{k:012}");
        let copy = original.replace(S1, &id).replace(
            "2026-11-02",
            &(day + chrono::Days::new(k as u64)).to_string(),
        );
        std::fs::write(dir.join(format!("{id}.jsonl")), copy).unwrap();
    }
    fixture
}

#[tokio::test]
async fn sessions_come_in_pages_with_a_footer_while_more_follow() {
    let h = TestServer::on(with_copies(60)).await;
    let copy = |k: usize| format!("cla:c0c0c0c0-c0c0-4c0c-8c0c-{k:012}");
    let args = |extra: Value| {
        let mut args = json!({ "text": "backoff", "role": ["agent"], "sort": "newest" });
        args.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        args
    };

    let first = h.call_ok("search_sessions", args(json!({}))).await;
    assert_eq!(first.structured["total"], 61);
    assert_eq!(first.structured["truncated"], true);
    assert_eq!(ids(&first).len(), 10, "limit defaults to 10");
    assert_eq!(ids(&first)[0], copy(60));
    assert!(
        first
            .text
            .ends_with("\n\n51 more: call again with offset=10"),
        "{}",
        first.text
    );

    let next = h
        .call_ok("search_sessions", args(json!({ "offset": 10, "limit": 2 })))
        .await;
    assert_eq!(next.structured["offset"], 10);
    assert_eq!(ids(&next), [copy(50), copy(49)]);

    let last = h
        .call_ok("search_sessions", args(json!({ "offset": 60 })))
        .await;
    assert_eq!(ids(&last), [format!("cla:{S1}")]);
    assert_eq!(last.structured["truncated"], false);
    assert!(!last.text.contains("more: call again"), "{}", last.text);

    let capped = h
        .call_ok(
            "search_sessions",
            args(json!({ "limit": 500, "hitsPerSession": 99 })),
        )
        .await;
    assert_eq!(ids(&capped).len(), 50, "limit is capped at 50");
    assert!(capped.text.ends_with("11 more: call again with offset=50"));

    let few = h
        .call_ok(
            "search_sessions",
            json!({ "text": "rate limit", "harness": ["cla"], "hitsPerSession": 1 }),
        )
        .await;
    assert_eq!(
        few.structured["sessions"][0]["hits"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        few.structured["sessions"][0]["hitCount"], 3,
        "every hit counted"
    );
}

#[tokio::test]
async fn a_bad_argument_is_an_error_with_a_hint_and_no_transcript_text() {
    let h = TestServer::on(Fixture::of(&["cla"])).await;
    let errors = [
        (json!({ "text": "rate (limit", "mode": "regex" }), "regex"),
        (
            json!({ "text": "rate", "after": "2026-11-01", "before": "2026-10-01" }),
            "`before` (2026-10-01) is earlier than `after` (2026-11-01)",
        ),
        (
            json!({ "text": "rate", "after": "1d", "before": "30d" }),
            "is earlier than `after`",
        ),
        (
            json!({ "text": "rate", "harness": ["cla", "claude"] }),
            "`claude` is not a harness code. Valid codes: cla, ",
        ),
        (
            json!({ "text": "rate", "role": ["bot"] }),
            "`bot` is not a role",
        ),
        (json!({ "text": "rate", "after": "soon" }), "`after` (soon)"),
        (
            json!({ "text": "Limit harness:nope" }),
            "unknown harness `nope`",
        ),
    ];
    for (args, hint) in errors {
        let text = h.call_err("search_sessions", args.clone()).await;
        assert!(text.contains(hint), "{args}: {text}");
        for quoted in ["Why does the API", "Rate Limit error", "backoff"] {
            assert!(!text.contains(quoted), "{args}: {text}");
        }
    }
    let codes = h
        .call_err("search_sessions", json!({ "harness": ["x"] }))
        .await;
    for code in ["cla", "cdx", "opc", "aid", "zed"] {
        assert!(codes.contains(code), "{codes}");
    }
}

/// Adds a user Message holding `content` to S1, before its last line (which the fixture leaves
/// half written, as a live Session would).
fn with_message(fixture: &Fixture, content: &str) {
    let path = fixture
        .home
        .path()
        .join(format!(".claude/projects/-tmp-demo/{S1}.jsonl"));
    let line = json!({
        "parentUuid": null, "isSidechain": false, "userType": "external", "cwd": "/tmp/demo",
        "sessionId": S1, "version": "2.1.341", "gitBranch": "HEAD", "entrypoint": "cli",
        "timestamp": "2026-11-02T14:10:00.000Z", "uuid": format!("u-{}", content.len()),
        "type": "user", "message": {"role": "user", "content": content}
    });
    let lines = std::fs::read_to_string(&path).unwrap();
    let at = lines.rfind('\n').unwrap() + 1;
    let lines = format!("{}{line}\n{}", &lines[..at], &lines[at..]);
    std::fs::write(&path, lines).unwrap();
}

#[tokio::test]
async fn a_long_message_is_cut_to_600_characters_around_its_first_match() {
    let fixture = Fixture::of(&["cla"]);
    let middle = format!("{}needle {}", "café ".repeat(200), "zut ".repeat(250));
    let start = format!("needle {}", "über ".repeat(200));
    with_message(&fixture, &middle);
    with_message(&fixture, &start);
    let h = TestServer::on(fixture).await;

    let out = h
        .call_ok("search_sessions", json!({ "text": "needle" }))
        .await;
    let hits = out.structured["sessions"][0]["hits"].as_array().unwrap();
    assert_eq!(hits.len(), 2, "{:#}", out.structured);
    for hit in hits {
        let text = hit["text"].as_str().unwrap();
        let chars: Vec<char> = text.chars().collect();
        assert_eq!(chars.len(), 600, "{text}");
        assert!(text.ends_with('…'), "{text}");
        let [start, end] = [0, 1].map(|i| hit["ranges"][0][i].as_u64().unwrap() as usize);
        let found: String = chars[start..end].iter().collect();
        assert_eq!(found, "needle", "{hit}");
    }
    assert!(hits[0]["text"].as_str().unwrap().starts_with('…'));
    assert!(hits[1]["text"].as_str().unwrap().starts_with("needle über"));

    // The readable text keeps one short line per Hit.
    let line = out
        .text
        .lines()
        .find(|l| l.contains("needle über"))
        .unwrap();
    assert!(line.chars().count() < 140, "{line}");
}

#[tokio::test]
async fn planted_secrets_never_reach_a_result() {
    let h = TestServer::on(Fixture::of(&["secrets"])).await;
    for args in [
        json!({ "text": "planted token" }),
        json!({ "text": "DB_PASSWORD" }),
        json!({ "text": "ghp_eJGSSuZoaI0pNbmzNeN6vtVu8JfWJ7pq3wET" }),
        json!({ "text": "ghp_[A-Za-z0-9]+", "mode": "regex" }),
    ] {
        let out = h.call_ok("search_sessions", args.clone()).await;
        let all = format!("{}\n{}", out.text, out.structured);
        for secret in [
            "ghp_eJGSSuZoaI0pNbmzNeN6vtVu8JfWJ7pq3wET",
            "eJGSSuZoaI0pNbmzNeN6vtVu8JfWJ7pq3wET",
            "Q4yWzSDWQwzSuL8tJNonKSf6e5vX",
        ] {
            assert!(!all.contains(secret), "{args}: {all}");
        }
    }
    let out = h
        .call_ok("search_sessions", json!({ "text": "planted token" }))
        .await;
    assert_eq!(out.structured["total"], 1, "the Session is still found");
}

#[tokio::test]
async fn search_sessions_leaves_the_stores_untouched() {
    let h = TestServer::start().await;
    h.call_ok("search_sessions", json!({ "text": "rate limit" }))
        .await;
    h.call_ok(
        "search_sessions",
        json!({ "text": "re.ry", "mode": "regex", "project": ".", "hitsPerSession": 10 }),
    )
    .await;
    h.call_ok("search_sessions", json!({ "sort": "oldest", "limit": 50 }))
        .await;
    h.assert_stores_unchanged();
}
