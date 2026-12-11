import json, os, sys
home = sys.argv[1]
def w(path, lines, raw=None, partial=None):
    p = os.path.join(home, path); os.makedirs(os.path.dirname(p), exist_ok=True)
    with open(p, 'w') as f:
        for l in lines:
            f.write(l if isinstance(l, str) else json.dumps(l, separators=(',', ':')))
            f.write('\n')
        if partial: f.write(partial)

n = 0
def R(sid, ts, typ, cwd, branch="main", parent=True, **kw):
    global n; n += 1
    r = {"uuid": f"u{n:04d}", "parentUuid": f"u{n-1:04d}" if parent and n > 1 else None, "sessionId": sid,
         "timestamp": ts, "type": typ, "cwd": cwd, "version": "0.29.8"}
    if branch: r["gitBranch"] = branch
    r.update(kw); return r
def user(text): return {"role": "user", "parts": [{"text": text}]}
def model(*parts): return {"role": "model", "parts": list(parts)}

P = ".qwen/projects/-work-demo/chats/"
A = "a0a0a0a0-0000-4000-8000-000000000001"
B = "a0a0a0a0-0000-4000-8000-000000000002"
C = "a0a0a0a0-0000-4000-8000-000000000003"
M = "a0a0a0a0-0000-4000-8000-000000000004"
t = lambda d, m: f"2026-12-{d:02d}T08:{m:02d}:00.000Z"
cwd = "/work/demo"

a = [
    R(A, t(5, 0), "user", cwd, message=user("Why does the parser choke on nested quotes?")),
    R(A, t(5, 1), "assistant", cwd, model="qwen3-coder-plus", message=model(
        {"text": "thinking about escapes", "thought": True},
        {"text": "The tokenizer ends a string at any quote:\n\n```rust\nif c == '\"' && !escaped { end(); }\n```\n\nTrack escapes."})),
    R(A, t(5, 2), "assistant", cwd, model="qwen3-coder-plus", message=model(
        {"functionCall": {"id": "call_1", "name": "run_shell_command", "args": {"command": "cargo test parser", "description": "tests"}}})),
    R(A, t(5, 3), "tool_result", cwd, message={"role": "user", "parts": [{"functionResponse": {"id": "call_1", "name": "run_shell_command", "response": {"output": "x"}}}]},
      toolCallResult={"callId": "call_1", "status": "success", "resultDisplay": {"type": "shell_result", "text": "cargo test parser", "output": "test nested_quotes ... FAILED", "directory": cwd, "exitCode": 101}}),
    R(A, t(5, 4), "assistant", cwd, model="qwen3-coder-plus", message=model(
        {"functionCall": {"id": "call_2", "name": "edit", "args": {"file_path": "/work/demo/src/lex.rs", "old_string": "a", "new_string": "b"}}})),
    R(A, t(5, 5), "tool_result", cwd, toolCallResult={"callId": "call_2", "status": "success", "resultDisplay": {
        "fileDiff": "Index: lex.rs\n===================================================================\n--- lex.rs\n+++ lex.rs\n@@ -1 +1 @@\n-if c == '\"' { end(); }\n+if c == '\"' && !escaped { end(); }",
        "fileName": "lex.rs", "filePath": "/work/demo/src/lex.rs", "originalContent": "old", "newContent": "new"}}),
    R(A, t(5, 6), "assistant", cwd, model="qwen3-max", message=model(
        {"functionCall": {"id": "call_3", "name": "read_file", "args": {"absolute_path": "/work/demo/README.md"}}})),
    R(A, t(5, 7), "tool_result", cwd, toolCallResult={"callId": "call_3", "status": "success", "resultDisplay": "Read README.md: demo parser"}),
    R(A, t(5, 8), "user", cwd, subtype="notification", message=user("background task finished")),
    R(A, t(5, 9), "system", cwd, subtype="session_model", systemPayload={"model": "qwen3-max"}),
]
w(P + A + ".jsonl", a)
with open(os.path.join(home, P + A + ".runtime.json"), "w") as f: f.write('{"status":"idle"}\n')

g1 = json.dumps(R(B, t(6, 2), "user", "/nonexistent/old", branch=None, message=user("Then drop the legacy CSV importer")), separators=(',', ':'))
g2 = json.dumps(R(B, t(6, 3), "assistant", "/nonexistent/old", branch=None, model="qwen3-coder-plus", message=model({"text": "Removed the importer module."})), separators=(',', ':'))
b = [
    R(B, t(6, 0), "user", "/nonexistent/old", branch=None, message=user("Where is the legacy CSV importer wired in?")),
    R(B, t(6, 1), "system", "/nonexistent/old", branch=None, subtype="chat_compression", systemPayload={"info": {}}),
    R(B, t(6, 1), "system", "/nonexistent/old", branch=None, subtype="brand_new_subtype"),
    g1 + g2,
    "{broken",
]
w(P + B + ".jsonl", b, partial='{"uuid":"u9999","type":"assis')
with open(os.path.join(home, P + B + ".title.json"), "w") as f: f.write(json.dumps({"title": "Legacy CSV importer"}) + '\n')

c = [R(C, t(7, 0), "user", "C:\\work\\demo", branch="main", message=user("Port the build script to PowerShell"))]
w(".qwen/projects/c--work-demo/chats/archive/" + C + ".jsonl", c)

m = [R(M, t(8, 0), "system", cwd, subtype="managed_session_header_v1", systemPayload={"v": 1})]
w(P + M + ".jsonl", m)
