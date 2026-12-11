//! Maps a harness's named tool call to one message role: shell commands become `Shell`, file
//! writes `Diff`, everything else `Tool`. Used by harnesses whose stores record tool calls only
//! as a name plus JSON arguments (Antigravity, Kiro).

use std::path::PathBuf;

use serde_json::Value;

use crate::model::Role;

const COMMAND_KEYS: &[&str] = &["command", "CommandLine", "commandLine", "cmd"];
const PATH_KEYS: &[&str] = &[
    "path",
    "file_path",
    "filePath",
    "TargetFile",
    "targetFile",
    "AbsolutePath",
];
const BODY_KEYS: &[&str] = &[
    "file_text",
    "fileText",
    "new_str",
    "newStr",
    "CodeContent",
    "ReplacementContent",
    "content",
    "text",
];

/// One tool call as a message: role, text and the files it wrote.
pub(super) struct ToolCall {
    pub(super) role: Role,
    pub(super) text: String,
    pub(super) files: Vec<PathBuf>,
}

/// Arguments recorded either as a JSON object or as a JSON string holding one.
pub(super) fn args_value(args: Option<&Value>) -> Value {
    match args {
        Some(Value::String(s)) => serde_json::from_str(s).unwrap_or(Value::String(s.clone())),
        Some(v) => v.clone(),
        None => Value::Null,
    }
}

fn first<'a>(args: &'a Value, keys: &[&str]) -> Option<&'a str> {
    keys.iter()
        .find_map(|k| args.get(*k).and_then(Value::as_str))
        .filter(|s| !s.trim().is_empty())
}

fn role_of(name: &str) -> Role {
    let n = name.to_ascii_lowercase();
    if ["command", "bash", "shell", "terminal"]
        .iter()
        .any(|k| n.contains(k))
    {
        Role::Shell
    } else if ["write", "replace", "edit", "patch", "create_file"]
        .iter()
        .any(|k| n.contains(k))
    {
        Role::Diff
    } else {
        Role::Tool
    }
}

/// `name` followed by the argument values, for tools aigrep has no special form for.
pub(super) fn tool_text(name: &str, args: &Value) -> String {
    let rest = match args {
        Value::Object(map) => map
            .values()
            .map(|v| match v {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            })
            .collect::<Vec<_>>()
            .join(" "),
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    if rest.is_empty() {
        name.to_owned()
    } else {
        format!("{name} {rest}")
    }
}

pub(super) fn tool_call(name: &str, args: &Value) -> ToolCall {
    match role_of(name) {
        Role::Shell => {
            if let Some(cmd) = first(args, COMMAND_KEYS) {
                return ToolCall {
                    role: Role::Shell,
                    text: cmd.to_owned(),
                    files: vec![],
                };
            }
        }
        Role::Diff => {
            if let Some(path) = first(args, PATH_KEYS) {
                let mut text = path.to_owned();
                if let Some(body) = first(args, BODY_KEYS) {
                    text.push('\n');
                    text.push_str(body);
                }
                return ToolCall {
                    role: Role::Diff,
                    text,
                    files: vec![PathBuf::from(path)],
                };
            }
        }
        _ => {}
    }
    ToolCall {
        role: Role::Tool,
        text: tool_text(name, args),
        files: vec![],
    }
}
