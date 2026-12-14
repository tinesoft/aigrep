//! Seam 2: the case row of the Settings screen (`[search] case`).

mod common;

use aigrep::app::Screen;
use common::{config_text, selected_row, Harness};
use ratatui::crossterm::event::KeyCode;

/// Moves the Settings selection down to the row labelled `label`.
fn select(h: &mut Harness, label: &str) {
    for _ in 0..20 {
        if selected_row(h).contains(&format!("{label}  ")) {
            return;
        }
        h.key(KeyCode::Down);
    }
    panic!("no {label} row:\n{}", h.screen());
}

fn hits(h: &Harness) -> usize {
    h.app.outcome().results().map_or(0, |r| r.hit_count)
}

#[test]
fn the_case_row_cycles_smart_ignore_exact_saves_and_reruns_the_query() {
    let mut h = Harness::new();
    h.search("Rate Limit");
    // Smart: a capital letter makes the query case-sensitive.
    assert_eq!(hits(&h), 1);
    h.key(KeyCode::Char('s'));
    select(&mut h, "case");
    assert!(
        selected_row(&mut h).contains("◂ smart ▸"),
        "{}",
        selected_row(&mut h)
    );

    h.key(KeyCode::Right);
    assert!(selected_row(&mut h).contains("◂ ignore ▸"));
    assert!(
        config_text(&h).contains("[search]\ncase = \"ignore\""),
        "{}",
        config_text(&h)
    );
    h.key(KeyCode::Esc);
    assert_eq!(h.app.screen(), Screen::Results);
    assert_eq!(hits(&h), 5);

    h.key(KeyCode::Char('s'));
    h.key(KeyCode::Right);
    assert!(selected_row(&mut h).contains("◂ exact ▸"));
    assert!(config_text(&h).contains("case = \"exact\""));
    h.key(KeyCode::Right);
    assert!(selected_row(&mut h).contains("◂ smart ▸"));
    assert!(!config_text(&h).contains("case"), "{}", config_text(&h));
}
