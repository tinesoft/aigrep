//! Seam 2: the transcript reader (`v`/`space` on a hit), drawn at 132×40.

mod common;

use aigrep::app::Screen;
use common::Harness;
use ratatui::crossterm::event::KeyCode;

/// Results for "rate limit", first hit (session 11111111, message 1) selected.
fn results() -> Harness {
    let mut h = Harness::new();
    h.search("rate limit");
    h
}

#[test]
fn v_opens_the_reader_at_the_selected_hit() {
    let mut h = results();
    h.key(KeyCode::Char('v'));
    assert_eq!(h.app.screen(), Screen::Reader);
    let screen = h.screen();
    assert!(screen.contains("≣ Transcript"));
    assert!(screen.contains("hit 1/3"));
    assert!(screen.contains("11111111…  ·  10 messages  ·  resume: claude --resume 11111111…"));
    insta::assert_snapshot!(screen);
}

#[test]
fn space_opens_the_reader_and_esc_returns_to_the_previous_layout() {
    let mut h = results();
    h.key(KeyCode::Char(' '));
    assert_eq!(h.app.screen(), Screen::Reader);
    h.key(KeyCode::Esc);
    assert_eq!(h.app.screen(), Screen::Results);
    assert_eq!(h.app.query(), "rate limit");
    assert!(h.screen().contains("Results · grouped by harness"));
}

/// The line of the current message's head (the one with `▌`).
fn current_head(h: &mut Harness) -> String {
    let screen = h.screen();
    screen
        .lines()
        .find(|l| l.contains("│ ▌"))
        .unwrap_or_else(|| panic!("no current message:\n{screen}"))
        .to_string()
}

#[test]
fn n_and_shift_n_step_through_hits_and_wrap() {
    let mut h = results();
    h.key(KeyCode::Char('v'));
    h.key(KeyCode::Char('n'));
    assert!(h.screen().contains("hit 2/3"));
    assert!(current_head(&mut h).contains("claude  14:05 ◆ hit"));
    h.key(KeyCode::Char('n'));
    h.key(KeyCode::Char('n'));
    assert!(h.screen().contains("hit 1/3"));
    h.key(KeyCode::Char('N'));
    assert!(h.screen().contains("hit 3/3"));
    assert!(current_head(&mut h).contains("you  14:09 ◆ hit"));
}

#[test]
fn the_hit_map_and_the_header_keys_are_clickable() {
    let mut h = results();
    h.key(KeyCode::Char('v'));
    h.click_text("◇ 14:09");
    assert!(h.screen().contains("hit 3/3"));
    assert!(h.screen().contains("◆ 14:09"));
    h.click_text("n next");
    assert!(h.screen().contains("hit 1/3"));
    h.click_text("N prev");
    assert!(h.screen().contains("hit 3/3"));
}

#[test]
fn j_k_and_page_down_scroll_the_transcript() {
    let mut h = results();
    h.key(KeyCode::Char('v'));
    let top = h.row(6);
    assert!(top.contains("you  14:03"), "{top}");
    h.key(KeyCode::Char('j'));
    assert!(h.row(6).contains("Why does the API client"));
    h.key(KeyCode::Char('k'));
    assert_eq!(h.row(6), top);
    h.key(KeyCode::PageDown);
    let screen = h.screen();
    assert!(!screen.contains("you  14:03"), "{screen}");
    h.key(KeyCode::Char('n'));
    // a hit jump brings the hit back into view
    assert!(current_head(&mut h).contains("claude  14:05"));
}

#[test]
fn a_subagent_session_names_its_parent_and_has_no_resume() {
    let mut h = Harness::new();
    h.search("handles the rate limit header");
    h.key(KeyCode::Char('v'));
    let screen = h.screen();
    assert!(screen.contains(
        "agent-a1…  ·  2 messages  ·  ↳ subagent of 11111111…  ·  resume: n/a — subagent · resume the parent"
    ), "{screen}");
    insta::assert_snapshot!(screen);
}

#[test]
fn a_truncated_message_says_reveal_shows_the_full_text() {
    let mut h = Harness::with_home(&|home| {
        let dir = home.join(".claude/projects/-tmp-big");
        std::fs::create_dir_all(&dir).unwrap();
        let id = "99999999-9999-4999-8999-999999999999";
        let big = "endless retry storm ".repeat(4_000);
        let line = format!(
            r#"{{"type":"user","cwd":"/tmp/big","sessionId":"{id}","timestamp":"2026-11-03T10:00:00.000Z","uuid":"u-1","message":{{"role":"user","content":"{big}"}}}}"#
        );
        std::fs::write(dir.join(format!("{id}.jsonl")), line + "\n").unwrap();
    });
    h.search("endless");
    h.key(KeyCode::Char('v'));
    h.key(KeyCode::End);
    let screen = h.screen();
    assert!(screen.contains("… truncated · R reveals full"), "{screen}");
}

#[test]
fn the_body_is_at_most_112_columns_wide() {
    let mut h = Harness::new();
    h.resize(200, 40);
    h.search("rate limit");
    h.key(KeyCode::Char('v'));
    let screen = h.screen();
    // the body's scrollbar-side edge: nothing of the body is drawn past column 5 + 112
    for line in screen.lines().skip(6).take(28) {
        let tail: String = line.chars().skip(5 + 112 + 1).take(60).collect();
        assert!(tail.trim().is_empty(), "drawn past the body: {line}");
    }
    let body = screen
        .lines()
        .find(|l| l.contains("Why does the API"))
        .unwrap();
    assert!(body.chars().count() == 200);
}

#[test]
fn roles_are_styled_like_the_prototype() {
    use ratatui::style::Modifier;
    let mut h = results();
    h.key(KeyCode::Char('v'));
    let p = h.app.palette();
    let buf = h.draw();
    let at = |h: &mut Harness, s: &str| h.find(s).unwrap_or_else(|| panic!("{s} not on screen"));
    // diff lines: `+` good, `-` bad, on panelAlt
    let (x, y) = at(&mut h, "+    sleep");
    assert_eq!(buf[(x, y)].fg, p.good);
    assert_eq!(buf[(x, y)].bg, p.panel_alt);
    let (x, y) = at(&mut h, "-    retry");
    assert_eq!(buf[(x, y)].fg, p.bad);
    // shell: `$ cmd` bold, output dim on panelAlt
    let (x, y) = at(&mut h, "$ cargo test");
    assert!(buf[(x + 2, y)].modifier.contains(Modifier::BOLD));
    let (x, y) = at(&mut h, "test result: ok");
    assert_eq!(buf[(x, y)].fg, p.dim);
    assert_eq!(buf[(x, y)].bg, p.panel_alt);
    // code on panelAlt; tool calls faint
    let (x, y) = at(&mut h, "let delay");
    assert_eq!(buf[(x, y)].bg, p.panel_alt);
    let (x, y) = at(&mut h, "Grep /tmp/demo");
    assert_eq!(buf[(x, y)].fg, p.faint);
    // matches in accent bold, current message on sel
    let (x, y) = at(&mut h, "Rate Limit error");
    assert_eq!(buf[(x, y)].fg, p.accent);
    let (x, y) = at(&mut h, "you  14:03");
    assert_eq!(buf[(x, y)].bg, p.sel);
}

#[test]
fn the_reader_steps_through_every_hit_of_a_capped_session() {
    // One session with 25 hits: a capped query keeps its first 20 for the rows.
    let mut h = Harness::with_home(&|home: &std::path::Path| {
        let dir = home.join(".claude/projects/-tmp-many");
        std::fs::create_dir_all(&dir).unwrap();
        let id = "99999999-0000-4000-8000-000000000000";
        let mut lines = String::new();
        for m in 0..25 {
            lines += &format!(
                concat!(
                    r#"{{"type":"user","cwd":"/tmp/many","sessionId":"{id}","#,
                    r#""timestamp":"2026-12-09T10:{m:02}:00.000Z","uuid":"u-{m}","#,
                    r#""message":{{"role":"user","content":"zanzibar question {m}"}}}}"#,
                    "\n"
                ),
                id = id,
                m = m
            );
        }
        std::fs::write(dir.join(format!("{id}.jsonl")), lines).unwrap();
    });
    h.search("zanzibar");
    h.key(KeyCode::Char('v'));
    assert!(h.screen().contains("hit 1/25"), "{}", h.screen());
}
