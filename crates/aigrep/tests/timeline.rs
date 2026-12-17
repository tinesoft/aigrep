//! Seam 2: layout 4, the Timeline (`drawTimeline`), drawn at 132×40.

mod common;

use aigrep::app::Screen;
use common::Harness;
use ratatui::crossterm::event::KeyCode;

/// "rate limit" in the Timeline.
fn timeline() -> Harness {
    let mut h = Harness::new();
    h.search("rate limit");
    h.key(KeyCode::Char('4'));
    h
}

#[test]
fn four_opens_the_timeline() {
    let mut h = timeline();
    assert_eq!(h.app.screen(), Screen::Timeline);
    let screen = h.screen();
    assert!(screen.contains("4/4  Timeline"), "{screen}");
    assert!(
        screen.contains("Timeline · 3 sessions by day, all harnesses"),
        "{screen}"
    );
    // The selected 6-minute session: 2 cells (the minimum) in accent, then its label.
    assert!(
        screen.contains("·      ██  cla  14:03 /tmp/demo"),
        "{screen}"
    );
    insta::assert_snapshot!(screen);
}

/// The `Session · …` header line of the lower block.
fn session_line(h: &mut Harness) -> String {
    let screen = h.screen();
    let i = screen
        .lines()
        .position(|l| l.contains("┤ Session · "))
        .unwrap_or_else(|| panic!("no session block:\n{screen}"));
    screen.lines().nth(i + 1).unwrap().to_string()
}

#[test]
fn left_and_right_move_between_sessions_of_the_day() {
    let mut h = timeline();
    assert!(session_line(&mut h).contains("11111111"));
    h.key(KeyCode::Right);
    let second = session_line(&mut h);
    assert!(!second.contains("11111111"), "{second}");
    h.key(KeyCode::Right);
    assert_eq!(session_line(&mut h), second, "stops at the last session");
    h.key(KeyCode::Char('h'));
    assert!(session_line(&mut h).contains("11111111"));
    h.key(KeyCode::Char('l'));
    assert_eq!(session_line(&mut h), second);
    h.key(KeyCode::Left);
    assert!(session_line(&mut h).contains("11111111"));
}

#[test]
fn up_and_down_move_by_day() {
    let mut h = timeline();
    h.key(KeyCode::Up);
    let screen = h.screen();
    assert!(screen.contains("▌ Tue 03 Nov"), "{screen}");
    assert!(screen.contains("No sessions this day"), "{screen}");
    assert!(screen.contains("pick another day with ↑↓"), "{screen}");
    h.key(KeyCode::Down);
    h.key(KeyCode::Right);
    h.key(KeyCode::Char('j'));
    h.key(KeyCode::Char('k'));
    assert!(h.screen().contains("▌ Mon 02 Nov"));
    assert!(
        session_line(&mut h).contains("11111111"),
        "a new day starts at its first session"
    );
}

/// Writes a Claude Code session in /tmp/tl with one "rate limit" line at each timestamp.
fn cla_session(home: &std::path::Path, id: &str, stamps: &[&str]) {
    let dir = home.join(".claude/projects/-tmp-tl");
    std::fs::create_dir_all(&dir).unwrap();
    let lines: String = stamps
        .iter()
        .enumerate()
        .map(|(i, ts)| {
            format!(
                concat!(
                    r#"{{"type":"user","cwd":"/tmp/tl","sessionId":"{id}","gitBranch":"main","#,
                    r#""timestamp":"{ts}","uuid":"u-{id}-{i}","#,
                    r#""message":{{"role":"user","content":"timeline rate limit {i}"}}}}"#,
                    "\n"
                ),
                id = id,
                ts = ts,
                i = i
            )
        })
        .collect();
    std::fs::write(dir.join(format!("{id}.jsonl")), lines).unwrap();
}

/// Adds a six-hour session yesterday (Wed 09 Dec) and one from January (older), and
/// selects today (Thu 10 Dec, no sessions).
fn timeline_with_extra_sessions() -> Harness {
    let mut h = Harness::with_home(&|home| {
        cla_session(
            home,
            "aaaaaaaa-0000-4000-8000-000000000000",
            &["2026-12-09T06:00:00.000Z", "2026-12-09T12:00:00.000Z"],
        );
        cla_session(
            home,
            "bbbbbbbb-0000-4000-8000-000000000000",
            &["2026-01-05T09:00:00.000Z"],
        );
    });
    h.search("rate limit");
    h.key(KeyCode::Char('4'));
    for _ in 0..40 {
        h.key(KeyCode::Up);
    }
    h
}

#[test]
fn blocks_are_as_wide_as_the_session_is_long() {
    let mut h = timeline_with_extra_sessions();
    let screen = h.screen();
    let wed = screen.lines().find(|l| l.contains("Wed 09 Dec")).unwrap();
    // 84 grid cells for 24 h: 6 h is 21 cells, starting at 06:00 (cell 21).
    let start = wed.find('█').map(|b| wed[..b].chars().count()).unwrap();
    assert_eq!(start, 19 + 21, "{wed}");
    assert_eq!(wed.matches('█').count(), 21, "{wed}");
    assert!(wed.ends_with("1 · 2 │   "), "{wed}");
    insta::assert_snapshot!(screen);
}

#[test]
fn sessions_older_than_forty_days_share_the_older_row() {
    let mut h = timeline_with_extra_sessions();
    assert!(h.screen().contains("▌ Thu 10 Dec"));
    for _ in 0..45 {
        h.key(KeyCode::Down);
    }
    h.key(KeyCode::Right); // newest first: the fixtures' October session, then January
    let screen = h.screen();
    assert!(screen.contains("▌ older"), "{screen}");
    assert!(session_line(&mut h).contains("bbbbbbbb"), "{screen}");
    assert!(screen.contains("Session · Mon 05 Jan 09:00"), "{screen}");
}

#[test]
fn weekends_are_faint_and_the_legend_names_every_family() {
    let mut h = timeline();
    h.key(KeyCode::Up); // Tue 03 Nov, so Sat 07 and Sun 08 Nov are on screen, unselected
    let buf = h.draw();
    let p = h.app.palette();
    let (x, y) = h.find("Sun 08 Nov").unwrap();
    assert_eq!(buf[(x, y)].fg, p.faint, "weekend");
    let (x, y) = h.find("Fri 06 Nov").unwrap();
    assert_eq!(buf[(x, y)].fg, p.fg, "weekday");
    let legend = h.screen();
    let legend = legend.lines().find(|l| l.contains("█ Anthropic")).unwrap();
    for f in [
        "Anthropic",
        "OpenAI",
        "Google",
        "GitHub",
        "xAI",
        "Mistral",
        "Editors",
        "Open-source",
    ] {
        assert!(legend.contains(&format!("█ {f} ")), "{legend}");
    }
}

#[test]
fn clicking_a_block_or_a_day_selects_it() {
    let mut h = timeline_with_extra_sessions();
    let (x, y) = h.find("Wed 09 Dec").unwrap();
    h.click(x, y);
    assert!(session_line(&mut h).contains("aaaaaaaa"));
    for _ in 0..37 {
        h.key(KeyCode::Down);
    }
    let mon = h.find("Mon 02 Nov").unwrap().1;
    let row = h.row(mon);
    let bx = row.find('█').map(|b| row[..b].chars().count()).unwrap();
    h.click(bx as u16, mon);
    assert!(h.screen().contains("▌ Mon 02 Nov"));
}

#[test]
fn v_reads_the_selected_session_and_esc_comes_back() {
    let mut h = timeline();
    h.key(KeyCode::Char('v'));
    assert_eq!(h.app.screen(), Screen::Reader);
    assert!(h.screen().contains("hit 1/3"));
    h.key(KeyCode::Esc);
    assert_eq!(h.app.screen(), Screen::Timeline);
}

#[test]
fn the_sessions_stat_and_browse_four_open_the_timeline() {
    let mut h = Harness::new();
    h.key(KeyCode::Esc); // leave typing: single keys act
    h.key(KeyCode::Char('4'));
    assert_eq!(h.app.screen(), Screen::Timeline);
    assert_eq!(h.app.query(), "rate limit after:90d");
    assert!(h.screen().contains("Session · "));

    let mut h = Harness::new();
    h.search("rate limit");
    h.click_text("sessions   ◫");
    assert_eq!(h.app.screen(), Screen::Timeline);
}

#[test]
fn the_timeline_fits_an_80_by_24_terminal() {
    let mut h = Harness::sized(aigrep::config::Config::default(), 80, 24);
    h.search("rate limit");
    h.key(KeyCode::Char('4'));
    insta::assert_snapshot!(h.screen());
}
