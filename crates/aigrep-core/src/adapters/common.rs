//! Helpers shared by the adapters: directory listing, JSON access, parse-error counting and
//! splitting agent prose on fenced code blocks.

use std::fs;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde_json::Value;

use super::{AdapterWarning, Sink};
use crate::model::Role;

/// `Session::resume_off` for subagent sessions.
pub(super) const SUBAGENT_RESUME_OFF: &str = "subagent · resume the parent session";

pub(super) fn sorted_entries(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = fs::read_dir(dir)
        .map(|rd| rd.filter_map(|e| e.ok().map(|e| e.path())).collect())
        .unwrap_or_default();
    out.sort();
    out
}

pub(super) fn sorted_dirs(dir: &Path) -> Vec<PathBuf> {
    sorted_entries(dir)
        .into_iter()
        .filter(|p| p.is_dir())
        .collect()
}

pub(super) fn str_at<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str)
}

#[derive(Default)]
pub(super) struct ParseErrors {
    pub(super) count: u32,
    pub(super) first: String,
}

impl ParseErrors {
    /// Counts one error, keeping the first one's description.
    pub(super) fn add(&mut self, what: impl FnOnce() -> String) {
        if self.count == 0 {
            self.first = what();
        }
        self.count += 1;
    }

    /// Reports the errors, if any, as one warning.
    pub(super) fn report(self, out: &mut dyn Sink) {
        if self.count > 0 {
            out.warning(AdapterWarning::ParseErrors {
                count: self.count,
                first: self.first,
            });
        }
    }
}

pub(super) fn between<'a>(s: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let start = s.find(open)? + open.len();
    let end = s[start..].find(close)? + start;
    Some(&s[start..end])
}

pub(super) fn append(text: &mut String, more: &str) {
    if more.trim().is_empty() {
        return;
    }
    if !text.is_empty() {
        text.push('\n');
    }
    text.push_str(more);
}

/// Splits agent prose on fenced code blocks, in order: prose is `Agent`, fences are `Code`.
pub(super) fn split_fences(text: &str) -> Vec<(Role, Option<String>, String)> {
    let mut out = vec![];
    let mut buf: Vec<&str> = vec![];
    let mut fence: Option<Option<String>> = None;
    let flush = |out: &mut Vec<_>, buf: &mut Vec<&str>, role, lang| {
        let joined = buf.join("\n");
        let body = if role == Role::Code {
            joined.trim_matches('\n')
        } else {
            joined.trim()
        };
        if !body.trim().is_empty() {
            out.push((role, lang, body.to_owned()));
        }
        buf.clear();
    };
    for line in text.lines() {
        if let Some(rest) = line.trim_start().strip_prefix("```") {
            match fence.take() {
                Some(lang) => flush(&mut out, &mut buf, Role::Code, lang),
                None => {
                    flush(&mut out, &mut buf, Role::Agent, None);
                    let lang = rest.trim();
                    fence = Some((!lang.is_empty()).then(|| lang.to_owned()));
                }
            }
        } else {
            buf.push(line);
        }
    }
    match fence {
        Some(lang) => flush(&mut out, &mut buf, Role::Code, lang),
        None => flush(&mut out, &mut buf, Role::Agent, None),
    }
    out
}

/// Distinct values, most frequent first, ties in order of first appearance.
pub(super) fn by_use(uses: &[String]) -> Vec<String> {
    let mut counts: Vec<(&String, usize)> = vec![];
    for m in uses {
        match counts.iter_mut().find(|(n, _)| *n == m) {
            Some((_, c)) => *c += 1,
            None => counts.push((m, 1)),
        }
    }
    counts.sort_by_key(|c| std::cmp::Reverse(c.1));
    counts.into_iter().map(|(m, _)| m.clone()).collect()
}

/// The modification time of a file, for sessions whose store records no time.
pub(super) fn mtime(path: &Path) -> DateTime<Utc> {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .map(DateTime::<Utc>::from)
        .unwrap_or_default()
}

/// An RFC 3339 timestamp.
pub(super) fn parse_ts(text: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(text)
        .ok()
        .map(|t| t.with_timezone(&Utc))
}

/// Calls `record` for every JSON object of a JSONL text, in order. Lines holding several records
/// glued together (`}{`) yield each of them. A trailing line without its newline that fails to
/// parse is a live write in progress and is ignored; other bad lines are counted in `errors`.
pub(super) fn read_jsonl(text: &str, errors: &mut ParseErrors, mut record: impl FnMut(&Value)) {
    let complete = text.ends_with('\n');
    let lines: Vec<&str> = text.lines().collect();
    for (n, line) in lines.iter().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let mut stream = serde_json::Deserializer::from_str(line).into_iter::<Value>();
        let mut bad = None;
        for value in &mut stream {
            match value {
                Ok(v) if v.is_object() => record(&v),
                Ok(_) => bad = Some("not a record".to_owned()),
                Err(e) => {
                    bad = Some(e.to_string());
                    break;
                }
            }
        }
        match bad {
            Some(_) if !complete && n + 1 == lines.len() => {}
            Some(why) => errors.add(|| format!("line {}: {why}", n + 1)),
            None => {}
        }
    }
}

/// `name` followed by the tool's string arguments.
pub(super) fn tool_text(name: &str, args: &Value) -> String {
    let values: Vec<&str> = match args {
        Value::Object(map) => map.values().filter_map(Value::as_str).collect(),
        _ => vec![],
    };
    format!("{name} {}", values.join(" ")).trim_end().to_owned()
}
