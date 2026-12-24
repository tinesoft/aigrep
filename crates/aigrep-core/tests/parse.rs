//! The query parser, as a pure function from text to typed tokens (the query bar colours them).

use aigrep_core::{tokenize, MatchMode, TokenKind};

/// (token text, kind) pairs, with invalid reasons dropped.
fn kinds(text: &str, mode: MatchMode) -> Vec<(&str, Kind)> {
    tokenize(text, mode)
        .into_iter()
        .map(|t| {
            let kind = match t.kind {
                TokenKind::FacetKey => Kind::Key,
                TokenKind::FacetValue => Kind::Value,
                TokenKind::Invalid { .. } => Kind::Bad,
                TokenKind::Text => Kind::Text,
            };
            (&text[t.span], kind)
        })
        .collect()
}

#[derive(Debug, PartialEq)]
enum Kind {
    Key,
    Value,
    Bad,
    Text,
}
use Kind::*;

#[test]
fn free_text_words_are_text_tokens() {
    assert_eq!(
        kinds("rate  limit", MatchMode::Literal),
        [("rate", Text), ("limit", Text)]
    );
}

#[test]
fn a_facet_splits_into_its_key_and_each_comma_value() {
    assert_eq!(
        kinds("harness:cla,cdx retry", MatchMode::Literal),
        [
            ("harness:", Key),
            ("cla", Value),
            ("cdx", Value),
            ("retry", Text)
        ]
    );
}

#[test]
fn a_negated_facet_key_includes_the_minus() {
    assert_eq!(
        kinds("-role:tool", MatchMode::Literal),
        [("-role:", Key), ("tool", Value)]
    );
}

#[test]
fn invalid_values_are_marked_one_by_one() {
    assert_eq!(
        kinds("harness:cla,xyz role:boss", MatchMode::Literal),
        [
            ("harness:", Key),
            ("cla", Value),
            ("xyz", Bad),
            ("role:", Key),
            ("boss", Bad)
        ]
    );
}

#[test]
fn a_facet_with_no_value_is_invalid() {
    assert_eq!(kinds("role:", MatchMode::Literal), [("role:", Bad)]);
}

#[test]
fn every_facet_key_accepts_its_values() {
    let text = "harness:cla role:user,agent,tool,shell,diff,code after:7d before:2026-11-01 \
                after:12h,2w project:demo branch:main model:opus";
    assert!(kinds(text, MatchMode::Literal)
        .iter()
        .all(|(_, k)| matches!(k, Key | Value)));
    assert_eq!(
        kinds("after:soon before:2026-13-01", MatchMode::Literal),
        [
            ("after:", Key),
            ("soon", Bad),
            ("before:", Key),
            ("2026-13-01", Bad)
        ]
    );
}

#[test]
fn facet_keys_ignore_case() {
    assert_eq!(
        kinds("Harness:CLA", MatchMode::Literal),
        [("Harness:", Key), ("CLA", Value)]
    );
}

#[test]
fn a_quoted_facet_value_keeps_its_spaces() {
    assert_eq!(
        kinds("project:\"my app\" x", MatchMode::Literal),
        [("project:", Key), ("\"my app\"", Value), ("x", Text)]
    );
}

#[test]
fn an_unknown_key_is_invalid_in_literal_and_fuzzy_but_text_in_regex() {
    for mode in [MatchMode::Literal, MatchMode::Fuzzy] {
        assert_eq!(kinds("foo:bar", mode), [("foo:bar", Bad)], "{mode:?}");
    }
    assert_eq!(kinds("foo:bar", MatchMode::Regex), [("foo:bar", Text)]);
    assert_eq!(
        kinds("https?://x", MatchMode::Regex),
        [("https?://x", Text)]
    );
}

#[test]
fn tokens_that_are_not_a_word_before_a_colon_are_text() {
    assert_eq!(
        kinds("client.rs:12 a:b:c", MatchMode::Literal),
        [("client.rs:12", Text), ("a:b:c", Bad)]
    );
}

#[test]
fn phrases_and_exclusions_are_single_text_tokens() {
    assert_eq!(
        kinds("\"rate limit\" -\"no limit\" -retry", MatchMode::Literal),
        [
            ("\"rate limit\"", Text),
            ("-\"no limit\"", Text),
            ("-retry", Text)
        ]
    );
}

#[test]
fn facets_are_parsed_in_regex_mode() {
    assert_eq!(
        kinds("role:user \\w+: x", MatchMode::Regex),
        [
            ("role:", Key),
            ("user", Value),
            ("\\w+:", Text),
            ("x", Text)
        ]
    );
}

#[test]
fn invalid_tokens_say_why() {
    let tokens = tokenize("harnes:cla", MatchMode::Literal);
    let TokenKind::Invalid { reason } = &tokens[0].kind else {
        panic!("{tokens:?}")
    };
    assert!(reason.contains("harnes"), "{reason}");
}

#[test]
fn the_removed_facet_takes_only_yes_or_no() {
    assert_eq!(
        kinds("removed:yes,No,maybe", MatchMode::Literal),
        [
            ("removed:", Key),
            ("yes", Value),
            ("No", Value),
            ("maybe", Bad)
        ]
    );
    let tokens = tokenize("removed:maybe", MatchMode::Literal);
    let TokenKind::Invalid { reason } = &tokens[1].kind else {
        panic!("{tokens:?}")
    };
    assert_eq!(reason, "`maybe` is not yes or no");
}

#[test]
fn a_date_facet_value_resolves_to_a_time_as_the_search_reads_it() {
    use aigrep_core::time_of;
    use chrono::{TimeZone, Utc};
    let now = Utc.with_ymd_and_hms(2026, 12, 10, 12, 0, 0).unwrap();
    assert_eq!(
        time_of("7d", now),
        Some(Utc.with_ymd_and_hms(2026, 12, 3, 12, 0, 0).unwrap())
    );
    assert_eq!(
        time_of("12H", now),
        Some(Utc.with_ymd_and_hms(2026, 12, 10, 0, 0, 0).unwrap())
    );
    assert_eq!(
        time_of("2026-11-01", now),
        Some(Utc.with_ymd_and_hms(2026, 11, 1, 0, 0, 0).unwrap())
    );
    assert_eq!(
        time_of("2026-11-01T10:00:00+02:00", now),
        Some(Utc.with_ymd_and_hms(2026, 11, 1, 8, 0, 0).unwrap())
    );
    assert_eq!(time_of("soon", now), None);
}

#[test]
fn semantic_is_the_fourth_match_mode_in_tab_order() {
    let names: Vec<&str> = MatchMode::ALL.iter().map(|m| m.name()).collect();
    assert_eq!(names, ["literal", "regex", "fuzzy", "semantic"]);
    assert_eq!(MatchMode::from_name("semantic"), Some(MatchMode::Semantic));
}

#[test]
fn semantic_mode_parses_facets_and_quotes_as_literal_mode_does() {
    let text = "\"auth token\" expired -jwt role:user";
    assert_eq!(
        kinds(text, MatchMode::Semantic),
        kinds(text, MatchMode::Literal)
    );
}
