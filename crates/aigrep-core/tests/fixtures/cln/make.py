"""Writes the Cline fixture home (three stores). Run from crates/aigrep-core/tests/fixtures/cln:
python3 make.py"""
import json, os, shutil

P = "/home/user/proj"
T0 = 1764500000000  # 2025-11-30T10:53:20Z
t = lambda m: T0 + m * 60000

if os.path.isdir("home"):
    shutil.rmtree("home")


def write(path, value, raw=False):
    path = os.path.join("home", path)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as f:
        f.write(value if raw else json.dumps(value, indent=1))


ENV = lambda cwd, branch: (
    "<environment_details>\n# VSCode Visible Files\nsrc/api.ts\n\n"
    f"# Current Working Directory ({cwd}) Files\nsrc/\n\n"
    "# Workspace Configuration\n"
    + json.dumps({"workspaces": {cwd: {"hint": "api", "latestGitBranchName": branch}}}, indent=2)
    + "\n</environment_details>"
)

# Store A (editor globalStorage), Linux path: VS Code.
A = ".config/Code/User/globalStorage/saoudrizwan.claude-dev"
write(f"{A}/state/taskHistory.json", [
    {"id": "1764500000000", "ts": t(0), "task": "Why does the api client time out?\nmore detail", "tokensIn": 10,
     "tokensOut": 20, "totalCost": 0.01, "cwdOnTaskInitialization": f"{P}/api"},
    {"id": "1764500600000", "ts": t(10), "task": "STALE editor copy", "cwdOnTaskInitialization": f"{P}/api"},
])
task = f"{A}/tasks/1764500000000"
write(f"{task}/ui_messages.json", [
    {"ts": t(0), "type": "say", "say": "task", "text": "Why does the api client time out?\nmore detail"},
    {"ts": t(0) + 1, "type": "say", "say": "api_req_started",
     "text": json.dumps({"request": "<task>x</task>\n" + ENV(f"{P}/api", "fix/timeouts"), "tokensIn": 1})},
    {"ts": t(1), "type": "say", "say": "reasoning", "text": "thinking about sockets"},
    {"ts": t(1) + 1, "type": "say", "say": "text", "text": "The socket has no keepalive.\n```ts\nagent.keepAlive = true;\n```\nThat keeps it open.",
     "modelInfo": {"modelId": "claude-sonnet-5", "providerId": "anthropic", "mode": "act"}},
    {"ts": t(2), "type": "say", "say": "tool", "text": json.dumps(
        {"tool": "readFile", "path": f"{P}/api/src/api.ts", "content": f"{P}/api/src/api.ts"})},
    {"ts": t(3), "type": "ask", "ask": "tool", "text": json.dumps(
        {"tool": "editedExistingFile", "path": f"{P}/api/src/api.ts", "diff": "-agent.keepAlive = false;\n+agent.keepAlive = true;"})},
    {"ts": t(4), "type": "ask", "ask": "command", "text": "npm test"},
    {"ts": t(4) + 1, "type": "say", "say": "command_output", "text": "12 passing"},
    {"ts": t(5), "type": "ask", "ask": "followup", "text": json.dumps({"question": "Also raise the timeout?", "options": ["yes", "no"]})},
    {"ts": t(6), "type": "say", "say": "user_feedback", "text": "no, keepalive is enough"},
    {"ts": t(7), "type": "say", "say": "completion_result", "text": "Keepalive is on and the tests pass."},
    {"ts": t(7) + 1, "type": "say", "say": "error_retry", "text": "retired"},
])
write(f"{task}/api_conversation_history.json", [
    {"role": "user", "content": [{"type": "text", "text": "<task>\nWhy does the api client time out?\n</task>"},
                                 {"type": "text", "text": ENV(f"{P}/api", "fix/timeouts")}]},
    {"role": "assistant", "content": [{"type": "text", "text": "The socket has no keepalive."}]},
])
write(f"{task}/task_metadata.json", {
    "files_in_context": [{"path": "src/api.ts", "record_state": "active", "record_source": "cline_edited"}],
    "model_usage": [{"ts": t(1), "model_id": "claude-sonnet-5", "model_provider_id": "anthropic", "mode": "act"},
                    {"ts": t(5), "model_id": "claude-sonnet-5", "model_provider_id": "anthropic", "mode": "act"},
                    {"ts": t(6), "model_id": "gpt-5.5", "model_provider_id": "openai", "mode": "plan"}],
    "environment_history": []})
# A stale editor copy of a task that store B also holds (store B wins).
write(f"{A}/tasks/1764500600000/ui_messages.json", [
    {"ts": t(10), "type": "say", "say": "task", "text": "STALE editor copy"},
])

# Store A, macOS path: Cursor. No ui_messages.json: the api history is read instead; no history item.
C = "Library/Application Support/Cursor/User/globalStorage/saoudrizwan.claude-dev/tasks/1764501200000"
write(f"{C}/api_conversation_history.json", [
    {"role": "user", "content": "<task>\nRename the retry helper\n</task>\n" + ENV(f"{P}/gone", "main")},
    {"role": "assistant", "content": [
        {"type": "text", "text": "Renaming it.\n<replace_in_file>\n<path>src/retry.ts</path>\n</replace_in_file>"},
        {"type": "tool_use", "id": "t1", "name": "read_file", "input": {"path": "src/retry.ts"}}]},
    {"role": "user", "content": [{"type": "tool_result", "tool_use_id": "t1", "content": "export function retry() {}"}]},
])

# Store A, Windows path: VSCodium. Malformed ui_messages.json.
write("AppData/Roaming/VSCodium/User/globalStorage/saoudrizwan.claude-dev/tasks/1764501800000/ui_messages.json",
      '[{"ts": 1, "type": "say"', raw=True)

# Store B (~/.cline/data, legacy standalone host).
B = ".cline/data"
write(f"{B}/state/taskHistory.json", [
    {"id": "1764500600000", "ts": t(10), "task": "Add request ids to the logs", "cwdOnTaskInitialization": f"{P}/api",
     "modelId": "claude-opus-5"},
])
write(f"{B}/tasks/1764500600000/ui_messages.json", [
    {"ts": t(10), "type": "say", "say": "task", "text": "Add request ids to the logs"},
    {"ts": t(11), "type": "say", "say": "tool", "text": json.dumps(
        {"tool": "newFileCreated", "path": f"{P}/api/src/reqid.ts", "content": "export const reqId = () => crypto.randomUUID();"})},
    {"ts": t(12), "type": "say", "say": "completion_result", "text": "Request ids are logged."},
])

# Store C (SDK sessions).
S = f"{B}/sessions"
def sdk(sid, manifest, messages, version=1):
    write(f"{S}/{sid.split('__')[0]}/{sid}.json", {"version": version, "session_id": sid, **manifest})
    write(f"{S}/{sid.split('__')[0]}/{sid}.messages.json", messages, raw=isinstance(messages, str))

SYS = "You are Cline.\n# Workspace Configuration\n" + json.dumps(
    {"workspaces": {f"{P}/web": {"latestGitBranchName": "feat/cache"}}})
sdk("1764502400000_ab12c", {
    "source": "cli", "pid": 4242, "started_at": "2025-11-30T11:33:20Z", "ended_at": "2025-11-30T11:40:00Z",
    "status": "completed", "interactive": True, "provider": "anthropic", "model": "claude-sonnet-5",
    "cwd": f"{P}/web", "workspace_root": f"{P}/web", "metadata": {"title": "Cache the build"}},
    {"version": 1, "updated_at": "2025-11-30T11:39:00Z", "agent": "lead", "sessionId": "1764502400000_ab12c",
     "system_prompt": SYS, "messages": [
        {"role": "user", "ts": t(40), "content": [{"type": "text", "text": "Cache the build output"},
                                                   {"type": "file", "path": f"{P}/web/build.mjs", "content": "build()"}]},
        {"role": "assistant", "ts": t(41), "modelInfo": {"id": "claude-sonnet-5", "provider": "anthropic"}, "content": [
            {"type": "thinking", "thinking": "hmm"},
            {"type": "text", "text": "Checking the build first."},
            {"type": "tool_use", "id": "u1", "name": "run_commands", "input": {"commands": ["npm run build"]}},
            {"type": "tool_use", "id": "u2", "name": "apply_patch", "input": {
                "input": "*** Begin Patch\n*** Update File: build.mjs\n-build()\n+cached(build)()\n*** End Patch"}},
            {"type": "tool_use", "id": "u3", "name": "read_files", "input": {"file_paths": [f"{P}/web/cache.mjs"]}}]},
        {"role": "user", "ts": t(42), "content": [
            {"type": "tool_result", "tool_use_id": "u1", "name": "run_commands", "content": "built in 41s"},
            {"type": "tool_result", "tool_use_id": "u3", "name": "read_files", "content": [{"type": "text", "text": "export const cache = new Map()"}]}]},
        {"role": "assistant", "ts": t(43), "modelInfo": {"id": "claude-sonnet-5", "provider": "anthropic"},
         "content": "The build is cached now."},
    ]})
sdk("1764502400000_ab12c__explorer", {
    "source": "cli", "started_at": "2025-11-30T11:34:00Z", "status": "completed", "provider": "anthropic",
    "model": "claude-haiku-5", "cwd": f"{P}/web"},
    {"version": 1, "agent": "subagent", "sessionId": "1764502400000_ab12c__explorer", "messages": [
        {"role": "user", "ts": t(41) + 10, "content": "Find every place the build is invoked"},
        {"role": "assistant", "ts": t(41) + 20, "modelInfo": {"id": "claude-haiku-5"}, "content": "Only build.mjs calls it."}]})
# Imported from Claude Code: the cla fixture's main session.
sdk("1764503000000_cd34e", {
    "source": "vscode", "started_at": "2025-11-30T11:43:20Z", "status": "completed", "provider": "anthropic",
    "model": "claude-sonnet-5", "cwd": "/tmp/demo",
    "metadata": {"title": "Imported rate limit chat", "importedFrom": {
        "tool": "claude-code", "sourceSessionId": "11111111-1111-4111-8111-111111111111",
        "sourcePath": "~/.claude/projects/-tmp-demo/11111111-1111-4111-8111-111111111111.jsonl"}}},
    {"version": 1, "agent": "lead", "messages": [
        {"role": "user", "ts": t(50), "content": "Why does the API client keep failing with a Rate Limit error? (imported)"}]})
# Messages file cut off mid-write.
sdk("1764503600000_ef56g", {"source": "cli", "started_at": "2025-11-30T11:53:20Z", "cwd": f"{P}/web"},
    '{"version": 1, "messages": [{"role": "user", "content": "half')
# A manifest version aigrep does not know.
sdk("1764504200000_zz99z", {"source": "cli", "started_at": "2025-11-30T12:03:20Z", "cwd": f"{P}/web"},
    {"version": 1, "messages": [{"role": "user", "content": "from the future"}]}, version=2)
