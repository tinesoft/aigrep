"""Writes the Kiro fixture: one folder per store generation under a fake home.
  .kiro/sessions/<hash>/sess_<id>/   CLI V3 / IDE 1.0 (session.json + messages.jsonl + sub-executions/)
  .kiro/sessions/cli/<id>.{json,jsonl}  CLI 2.x
  .local/share/kiro-cli/data.sqlite3    CLI SQLite (conversations_v2 for 2.x, conversations for 1.x),
                                        committed as SQL text (data.sqlite3.sql)
  .config/Kiro/User/globalStorage/kiro.kiroagent/   IDE 0.x (<hash>/<exec>.chat, workspace-sessions/)
Run from crates/aigrep-core/tests/fixtures/kir: python3 make.py"""
import base64, datetime, json, os

H = "home"
P = "/home/user/proj"
T0 = 1764500000  # 2025-11-30T10:53:20Z
def iso(m): return datetime.datetime.fromtimestamp(T0 + m * 60, datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%S.000Z")
def ms(m): return (T0 + m * 60) * 1000

def write(path, data):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as f: f.write(data)
def jsonl(rows, tail=""):
    return "".join(r if isinstance(r, str) else json.dumps(r) + "\n" for r in rows) + tail
def q(v):
    if v is None: return "NULL"
    if isinstance(v, (int, float)): return str(v)
    if not isinstance(v, str): v = json.dumps(v)
    return "'" + v.replace("'", "''") + "'"

# --- V3 ------------------------------------------------------------------------------------
V3 = "k3000000-0000-4000-8000-000000000001"
d = f"{H}/.kiro/sessions/5d41402abc4b2a76/sess_{V3}"
write(f"{d}/session.json", json.dumps({"id": V3, "title": "Flaky login test", "modelId": "claude-sonnet-4.5",
    "workspacePaths": [f"{P}/auth"], "createdAt": iso(0), "lastModifiedAt": iso(9)}, indent=2) + "\n")
def ev(i, m, payload): return {"id": f"ev{i}", "timestamp": iso(m), "payload": payload}
write(f"{d}/messages.jsonl", jsonl([
    ev(0, 0, {"type": "turn_start", "executionId": "exec-1"}),
    ev(1, 0, {"type": "user", "content": "Why is the login test flaky?"}),
    ev(2, 1, {"type": "assistant", "operationType": "Reasoning", "content": "thinking, not indexed"}),
    ev(3, 1, {"type": "assistant", "content": "It races the session cookie. Await it:\n```ts\nawait page.waitForResponse('/session');\n```"}),
    ev(4, 2, {"type": "tool_call", "toolName": "executeBash", "args": {"command": "npm test -- login"}}),
    ev(5, 3, {"type": "tool_result", "content": "1 passing"}),
    ev(6, 4, {"type": "tool_call", "toolName": "fsWrite", "args": {"path": f"{P}/auth/test/login.spec.ts", "text": "await page.waitForResponse('/session');"}}),
    ev(7, 4, {"type": "tool_call", "name": "readFile", "input": {"path": f"{P}/auth/README.md"}}),
    "{broken line\n",
    ev(9, 5, {"type": "usage_summary", "promptTurnSummaries": []}),
    ev(10, 5, {"type": "turn_end"}),
]))
write(f"{d}/sub-executions/exec-sub-1.jsonl", jsonl([
    ev(0, 2, {"type": "user", "content": "Find every place the session cookie is read"}),
    ev(1, 3, {"type": "assistant", "content": [{"type": "text", "text": "Two places: middleware.ts and login.ts."}]}),
]))

# --- CLI 2.x -------------------------------------------------------------------------------
C2 = "c2000000-0000-4000-8000-000000000002"
write(f"{H}/.kiro/sessions/cli/{C2}.json", json.dumps({"session_id": C2, "title": "Bump the node version", "cwd": f"{P}/web",
    "created_at": iso(20), "updated_at": iso(24),
    "session_state": {"rts_model_state": {"model_info": {"model_id": "claude-haiku-4.5"}},
                      "conversation_metadata": {"user_turn_metadatas": [{"metering_usage": [{"value": 0.1, "unit": "credit"}]}]}}}, indent=2) + "\n")
write(f"{H}/.kiro/sessions/cli/{C2}.jsonl", jsonl([
    {"version": "v1", "kind": "Prompt", "data": {"content": [{"kind": "text", "data": "Bump node to 24 in CI"}], "meta": {"timestamp": T0 + 20 * 60}}},
    {"version": "v1", "kind": "AssistantMessage", "data": {"content": [
        {"kind": "text", "data": "Updating the workflow."},
        {"kind": "toolUse", "data": {"name": "fs_write", "input": {"path": f"{P}/web/.github/workflows/ci.yml", "new_str": "node-version: 24"}}},
        {"kind": "toolUse", "data": {"name": "execute_bash", "input": {"command": "npm ci"}}}]}},
    {"version": "v1", "kind": "ToolResults", "data": {"content": [{"kind": "text", "data": "added 812 packages"}]}},
    {"version": "v1", "kind": "Clear", "data": {}},
], tail='{"version": "v1", "kind": "Pro'))

# --- CLI SQLite (2.x conversations_v2, 1.x conversations) ----------------------------------------
def entry(prompt, assistant, m=None):
    user = {"content": {"Prompt": {"prompt": prompt}}}
    if m is not None: user["timestamp"] = iso(m)
    return {"user": user, "assistant": assistant}
V2 = "d2000000-0000-4000-8000-000000000003"
v2 = {"conversation_id": V2, "model_info": {"model_id": "claude-sonnet-4.5"}, "history": [
    entry("Why does the cron job run twice?", {"ToolUse": {"message_id": "m1", "content": "Checking the crontab.",
        "tool_uses": [{"id": "t1", "name": "execute_bash", "args": {"command": "crontab -l"}}]}}, 30),
    {"user": {"content": {"ToolUseResults": {"tool_use_results": [{"tool_use_id": "t1", "content": [{"Text": "0 * * * * run.sh"}], "status": "Success"}]}}},
     "assistant": {"Response": {"message_id": "m2", "content": "It is scheduled in both crontab and systemd."}}},
]}
V1 = "e1000000-0000-4000-8000-000000000004"
v1 = {"conversation_id": V1, "history": [[
    {"content": {"Prompt": {"prompt": "Explain the backup script"}}, "timestamp": iso(40)},
    {"Response": {"message_id": "m1", "content": "It tars /var/data nightly."}}]]}
sql = "PRAGMA journal_mode=WAL;\n"
sql += "CREATE TABLE conversations (key TEXT PRIMARY KEY, value TEXT);\n"
sql += "CREATE TABLE conversations_v2 (key TEXT NOT NULL, conversation_id TEXT NOT NULL, value TEXT NOT NULL, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL, PRIMARY KEY (key, conversation_id));\n"
sql += f"INSERT INTO conversations VALUES ({q(P + '/ops')}, {q(v1)});\n"
sql += f"INSERT INTO conversations_v2 VALUES ({q(P + '/ops')}, {q(V2)}, {q(v2)}, {ms(30)}, {ms(33)});\n"
sql += f"INSERT INTO conversations_v2 VALUES ({q(P + '/ops')}, 'bad', '{{not json', {ms(34)}, {ms(34)});\n"
write(f"{H}/.local/share/kiro-cli/data.sqlite3.sql", sql)

# --- IDE 0.x globalStorage -------------------------------------------------------------------
U = f"{H}/.config/Kiro/User"
WS = "0cc175b9c0f1b6a831c399e269772661"
write(f"{U}/workspaceStorage/{WS}/workspace.json", json.dumps({"folder": f"file://{P}/ide%20app"}) + "\n")
G = f"{U}/globalStorage/kiro.kiroagent"
write(f"{G}/{WS}/f00dfeed0001.chat", json.dumps({"executionId": "f00dfeed0001", "actionId": "act-1",
    "chat": [{"role": "human", "content": "<identity>system prompt, not indexed</identity>"},
             {"role": "human", "content": "Add dark mode to the settings page"},
             {"role": "bot", "content": "I'll read the theme file first.\n<tool_use><name>readFile</name><path>src/theme.ts</path></tool_use>"},
             {"role": "tool", "content": "export const light = {...}"},
             {"role": "bot", "content": "Dark mode added to settings."}],
    "metadata": {"modelId": "claude-sonnet-4", "modelProvider": "qdev", "workflow": "act", "workflowId": "wf-1",
                 "startTime": ms(50), "endTime": ms(52)}}, indent=2) + "\n")
write(f"{G}/{WS}/f00dfeed0002.chat", "{ not json\n")
b64 = base64.urlsafe_b64encode(f"{P}/spec".encode()).decode().rstrip("=")
W = "a0000000-0000-4000-8000-000000000005"
write(f"{G}/workspace-sessions/{b64}/{W}.json", json.dumps({"sessionId": W, "title": "Write the spec",
    "selectedModel": "claude-sonnet-4", "history": [
        {"message": {"role": "user", "content": "Draft a spec for CSV export"}},
        {"message": {"role": "assistant", "content": [{"type": "text", "text": "Spec drafted in requirements.md."}]}},
        {"message": {"role": "assistant", "content": "On it."}, "executionId": "x1"}]}, indent=2) + "\n")
write(f"{G}/workspace-sessions/{b64}/sessions.json", json.dumps([{"sessionId": W, "title": "Write the spec"}]) + "\n")
