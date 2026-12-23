//! `config.toml` stays a file the user can edit by hand (spec US91): saving changes only the
//! values aigrep owns.

use std::fs;

use aigrep_core::config::{Accent, Config, StoredSearch, ThemeMode};
use aigrep_core::MatchMode;

#[test]
fn saving_keeps_the_users_comments_and_layout() {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("config.toml");
    let hand_written = "\
# where my repos live
project_roots = [\"~/code\"]  # just the one

[ui]
# I like it dark at night
theme = \"dark\"
accent = \"teal\"  # the default, written down
";
    fs::write(&path, hand_written).unwrap();

    let mut cfg = Config::load(&path);
    cfg.ui.theme = ThemeMode::Light;
    cfg.save(&path).unwrap();

    let expected = hand_written.replace("theme = \"dark\"", "theme = \"light\"");
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);
}

#[test]
fn saving_over_a_broken_file_fails_and_leaves_it_alone() {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("config.toml");
    let half_edited = "project_roots = [\"~/code\"\n\n[ui]\ntheme = \"dark\"\n";
    fs::write(&path, half_edited).unwrap();

    let mut cfg = Config::load(&path);
    cfg.ui.theme = ThemeMode::Light;
    let err = cfg.save(&path).unwrap_err();

    assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);
    assert_eq!(fs::read_to_string(&path).unwrap(), half_edited);
}

#[test]
fn saving_after_one_bad_value_keeps_the_users_comments_and_unknown_keys() {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("config.toml");
    let one_typo = "\
# where my repos live
project_roots = [\"~/code\"]
future = 3  # a key from a newer aigrep

[ui]
theme = 3  # oops
accent = \"teal\"
density = \"compact\"
";
    fs::write(&path, one_typo).unwrap();

    let mut cfg = Config::load(&path);
    cfg.ui.accent = Accent::Indigo;
    cfg.save(&path).unwrap();

    let expected = one_typo.replace("accent = \"teal\"", "accent = \"indigo\"");
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);
}

#[test]
fn recording_a_search_keeps_the_comments_on_saved_searches() {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("config.toml");
    let hand_written = "\
# the ones I keep coming back to
[[saved]]
query = \"flaky test after:7d\"  # CI again
mode = \"literal\"
";
    fs::write(&path, hand_written).unwrap();

    let mut cfg = Config::load(&path);
    cfg.recent.push(StoredSearch {
        query: "rate limit".into(),
        mode: MatchMode::Literal,
        at: Some("2026-12-10T12:00:00+00:00".into()),
    });
    cfg.save(&path).unwrap();

    let text = fs::read_to_string(&path).unwrap();
    assert!(text.starts_with(hand_written), "{text}");
    assert_eq!(Config::load(&path).recent.len(), 1);
}

#[test]
fn one_bad_value_falls_back_to_its_default_and_the_rest_still_loads() {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("config.toml");
    let one_typo = "\
project_roots = [\"~/code\"]
editor = \"zed\"

[ui]
theme = \"purple\"
accent = \"amber\"

[[saved]]
query = \"flaky test\"
mode = \"regex\"

[[saved]]
mode = \"literal\"
";
    fs::write(&path, one_typo).unwrap();

    let cfg = Config::load(&path);

    assert_eq!(cfg.ui.theme, ThemeMode::Dark);
    assert_eq!(cfg.ui.accent, Accent::Amber);
    assert_eq!(cfg.editor.as_deref(), Some("zed"));
    assert_eq!(cfg.project_roots, Some(vec!["~/code".to_string()]));
    assert_eq!(cfg.saved.len(), 1);
}

#[test]
fn a_setting_left_at_its_default_is_not_written() {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("config.toml");

    let mut cfg = Config::default();
    cfg.ui.theme = ThemeMode::Light;
    cfg.save(&path).unwrap();
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "[ui]\ntheme = \"light\"\n"
    );

    cfg.ui.theme = ThemeMode::Dark;
    cfg.save(&path).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "");
}

#[test]
fn a_file_that_is_not_toml_reads_as_the_defaults() {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("config.toml");
    fs::write(&path, "editor = \"zed\"\n[ui\ntheme = \"light\"\n").unwrap();

    assert_eq!(Config::load(&path), Config::default());
}

#[test]
fn changing_a_bad_value_writes_over_it() {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("config.toml");
    fs::write(&path, "[ui]\ntheme = \"purple\"  # hmm\n").unwrap();

    let mut cfg = Config::load(&path);
    cfg.ui.theme = ThemeMode::Light;
    cfg.save(&path).unwrap();

    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "[ui]\ntheme = \"light\"  # hmm\n"
    );
}

fn every_setting_changed() -> Config {
    use aigrep_core::config::*;
    use aigrep_core::{Grouping, Sort};
    Config {
        editor: Some("nvim".into()),
        ui: Ui {
            theme: ThemeMode::Light,
            accent: Accent::Indigo,
            open_on: OpenOn::Last,
            layout: Layout::Tree,
            group_by: Grouping::Project,
            sort: Sort::Newest,
        },
        search: Search {
            mode: MatchMode::Regex,
            case: Case::Exact,
            after: After::Days30,
            per_group: PerGroup::Ten,
        },
        index: Index {
            watch: false,
            subagents: false,
            location: IndexLocation::Cache,
            removed: Removed::Delete,
        },
        privacy: Privacy {
            redact: false,
            allow_reveal: false,
            history: false,
        },
        actions: Actions {
            pane: Pane::WindowsTerminal,
            on_enter: OnEnter::Print,
        },
        ..Config::default()
    }
}

#[test]
fn every_setting_round_trips_under_its_table() {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("config.toml");
    let cfg = every_setting_changed();
    cfg.save(&path).unwrap();

    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "\
editor = \"nvim\"

[ui]
theme = \"light\"
accent = \"indigo\"
open_on = \"last\"
layout = \"tree\"
group_by = \"project\"
sort = \"newest\"

[search]
mode = \"regex\"
case = \"exact\"
after = \"30d\"
per_group = 10

[index]
watch = false
subagents = false
removed = \"delete\"
location = \"cache\"

[privacy]
redact = false
allow_reveal = false
history = false

[actions]
pane = \"windows-terminal\"
on_enter = \"print\"
"
    );
    assert_eq!(Config::load(&path), cfg);
}

#[test]
fn the_new_settings_default_when_missing() {
    use aigrep_core::config::*;
    let cfg = Config::default();
    assert_eq!(cfg.ui.open_on, OpenOn::Start);
    assert_eq!(cfg.ui.layout, Layout::Results);
    assert_eq!(cfg.search.case, Case::Smart);
    assert_eq!(cfg.search.after, After::Any);
    assert_eq!(cfg.search.per_group, PerGroup::Three);
    assert_eq!(cfg.search.per_group.count(), 3);
    assert!(cfg.index.watch && cfg.index.subagents);
    assert_eq!(cfg.index.location, IndexLocation::Data);
    assert_eq!(cfg.index.removed, Removed::Keep);
    assert!(cfg.privacy.redact && cfg.privacy.allow_reveal && cfg.privacy.history);
    assert_eq!(cfg.actions.pane, Pane::Auto);
    assert_eq!(cfg.actions.on_enter, OnEnter::Cd);
}

#[test]
fn each_new_setting_falls_back_on_its_own() {
    use aigrep_core::config::*;
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("config.toml");
    fs::write(
        &path,
        "\
[ui]
layout = \"grid\"
sort = \"newest\"

[search]
per_group = 7
after = \"7d\"
case = 1

[index]
watch = \"no\"
subagents = false
removed = \"archive\"

[privacy]
history = false
redact = \"maybe\"

[actions]
pane = \"screen\"
on_enter = \"copy\"
",
    )
    .unwrap();

    let cfg = Config::load(&path);
    assert_eq!(cfg.ui.layout, Layout::Results);
    assert_eq!(cfg.ui.sort, aigrep_core::Sort::Newest);
    assert_eq!(cfg.search.per_group, PerGroup::Three);
    assert_eq!(cfg.search.after, After::Days7);
    assert_eq!(cfg.search.case, Case::Smart);
    assert!(cfg.index.watch);
    assert!(!cfg.index.subagents);
    assert_eq!(cfg.index.removed, Removed::Keep);
    assert!(!cfg.privacy.history);
    assert!(cfg.privacy.redact);
    assert_eq!(cfg.actions.pane, Pane::Auto);
    assert_eq!(cfg.actions.on_enter, OnEnter::Copy);
}

#[test]
fn the_preview_lists_every_setting_with_its_value_as_saved() {
    use aigrep_core::config::Line;
    let mut cfg = Config::default();
    cfg.ui.theme = ThemeMode::Light;
    cfg.project_roots = Some(vec!["~/code".into()]);
    cfg.saved.push(StoredSearch {
        query: "x".into(),
        mode: MatchMode::Literal,
        at: None,
    });
    let text: Vec<String> = cfg
        .lines()
        .iter()
        .map(|l| match l {
            Line::Blank => String::new(),
            Line::Table(t) => format!("[{t}]"),
            Line::Entry { path, name, value } => format!("{name} = {value}  ({path})"),
        })
        .collect();
    assert_eq!(
        text,
        [
            "[ui]",
            "theme = \"light\"  (ui.theme)",
            "accent = \"teal\"  (ui.accent)",
            "open_on = \"start\"  (ui.open_on)",
            "layout = \"results\"  (ui.layout)",
            "group_by = \"harness\"  (ui.group_by)",
            "sort = \"relevance\"  (ui.sort)",
            "",
            "[search]",
            "mode = \"literal\"  (search.mode)",
            "case = \"smart\"  (search.case)",
            "after = \"any\"  (search.after)",
            "per_group = 3  (search.per_group)",
            "",
            "[index]",
            "watch = true  (index.watch)",
            "subagents = true  (index.subagents)",
            "removed = \"keep\"  (index.removed)",
            "location = \"data\"  (index.location)",
            "",
            "[privacy]",
            "redact = true  (privacy.redact)",
            "allow_reveal = true  (privacy.allow_reveal)",
            "history = true  (privacy.history)",
            "",
            "[actions]",
            "pane = \"auto\"  (actions.pane)",
            "on_enter = \"cd\"  (actions.on_enter)",
        ]
    );
    cfg.editor = Some("zed".into());
    assert_eq!(
        cfg.lines()[..2],
        [
            Line::Entry {
                path: "editor".into(),
                name: "editor".into(),
                value: "\"zed\"".into()
            },
            Line::Blank
        ]
    );
}

#[test]
fn putting_a_table_back_at_its_defaults_keeps_its_unknown_keys_and_comments() {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("config.toml");
    let hand_written = "\
[index]
watch = false
# note
future = 1
";
    fs::write(&path, hand_written).unwrap();

    let mut cfg = Config::load(&path);
    cfg.index.watch = true;
    cfg.save(&path).unwrap();

    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "\
[index]
# note
future = 1
"
    );
}

#[test]
fn putting_a_table_back_at_its_defaults_drops_it_when_nothing_else_is_in_it() {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("config.toml");
    fs::write(&path, "theme_note = 1\n\n[index]\nwatch = false\n").unwrap();

    let mut cfg = Config::load(&path);
    cfg.index.watch = true;
    cfg.save(&path).unwrap();

    assert_eq!(fs::read_to_string(&path).unwrap(), "theme_note = 1\n");
}

#[test]
fn a_configured_env_puts_the_index_where_the_config_says() {
    use aigrep_core::Env;
    let home = tempfile::TempDir::new().unwrap();
    let env = || {
        Env::new(home.path().into(), home.path().join("data"), [])
            .with_cache_dir(home.path().join("cache"))
    };
    assert_eq!(
        env().configured().index_dir(),
        home.path().join("data/aigrep")
    );

    fs::create_dir_all(home.path().join(".aigrep")).unwrap();
    fs::write(
        home.path().join(".aigrep/config.toml"),
        "[index]\nlocation = \"cache\"\n",
    )
    .unwrap();
    assert_eq!(
        env().configured().index_dir(),
        home.path().join("cache/aigrep")
    );
}
