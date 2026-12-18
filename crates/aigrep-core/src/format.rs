//! Formatting helpers every front end shares, so the TUI, the headless CLI and the MCP server
//! print the same words.

use chrono::{DateTime, Utc};

/// `just now`, `2m ago`, `3h ago`, `5d ago` (index freshness).
pub fn ago(now: DateTime<Utc>, t: DateTime<Utc>) -> String {
    let mins = (now - t).num_minutes().max(0);
    match mins {
        0 => "just now".into(),
        1..=59 => format!("{mins}m ago"),
        60..=1439 => format!("{}h ago", mins / 60),
        _ => format!("{}d ago", mins / 1440),
    }
}

/// `1.9 GB`, `84 MB`, `12 KB`.
pub fn bytes(n: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut v = n as f64;
    let mut u = 0;
    while v >= 1000.0 && u < UNITS.len() - 1 {
        v /= 1000.0;
        u += 1;
    }
    if u >= 3 && v < 10.0 {
        format!("{v:.1} {}", UNITS[u])
    } else {
        format!("{} {}", v.round() as u64, UNITS[u])
    }
}
