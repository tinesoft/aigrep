import json, os, sys
home = sys.argv[1]
S = os.path.join(home, ".grok/sessions")
def write(path, body):
    p = os.path.join(S, path); os.makedirs(os.path.dirname(p), exist_ok=True)
    with open(p, 'w') as f: f.write(body)
def jsonl(path, lines, partial=""):
    write(path, "".join((l if isinstance(l, str) else json.dumps(l, separators=(',', ':'))) + "\n" for l in lines) + partial)
def summary(path, **kw): write(path, json.dumps(kw, indent=2) + "\n")

BASE = 1796112000  # 2026-12-01T08:00:00Z
def U(sid, sec, update, method="session/update"):
    return {"timestamp": BASE + sec, "method": method, "params": {"sessionId": sid, "update": update}}
def chunk(kind, text): return {"sessionUpdate": kind, "content": {"type": "text", "text": text}}

A = "01938a7e-0000-7000-8000-00000000000a"
B = "01938a7e-0000-7000-8000-00000000000b"
C = "01938a7e-0000-7000-8000-00000000000c"
D = "01938a7e-0000-7000-8000-00000000000d"
E = "01938a7e-0000-7000-8000-00000000000e"

demo = "%2Ftmp%2Fdemo/"
summary(demo + A + "/summary.json", info={"id": A, "cwd": "/tmp/demo"}, created_at="2026-12-01T08:00:00Z",
    updated_at="2026-12-01T08:20:00Z", last_active_at="2026-12-01T08:10:00Z", current_model_id="grok-build",
    head_branch="main", generated_title="Fix the slugify unicode bug", session_summary="slug work",
    title_is_manual=False, chat_format_version=1, session_kind=None, hidden=False)
jsonl(demo + A + "/updates.jsonl", [
    U(A, 1, chunk("user_message_chunk", "Why does slugify ")),
    U(A, 1, chunk("user_message_chunk", "drop unicode letters?")),
    U(A, 2, chunk("agent_thought_chunk", "secret reasoning")),
    U(A, 3, chunk("agent_message_chunk", "It strips non-ASCII:\n\n```rust\n")),
    U(A, 3, chunk("agent_message_chunk", "s.retain(|c| c.is_ascii());\n```\n\nUse unicode-normalization.")),
    U(A, 4, {"sessionUpdate": "tool_call", "toolCallId": "t1", "title": "Execute `cargo test slug`", "kind": "execute",
        "status": "pending", "rawInput": {"command": "cargo test slug"}}),
    U(A, 5, {"sessionUpdate": "tool_call_update", "toolCallId": "t1", "status": "completed",
        "content": [{"type": "content", "content": {"type": "text", "text": "test slug_unicode ... FAILED"}}],
        "rawOutput": {"exit_code": 101, "command": "cargo test slug", "current_dir": "/tmp/demo", "output_for_prompt": "test slug_unicode ... FAILED"}}),
    U(A, 6, {"sessionUpdate": "tool_call", "toolCallId": "t2", "title": "Edit src/slug.rs", "kind": "edit", "status": "pending",
        "locations": [{"path": "/tmp/demo/src/slug.rs"}], "rawInput": {"file_path": "/tmp/demo/src/slug.rs"}}),
    U(A, 7, {"sessionUpdate": "tool_call_update", "toolCallId": "t2", "status": "completed",
        "content": [{"type": "diff", "path": "/tmp/demo/src/slug.rs", "oldText": "s.retain(|c| c.is_ascii());", "newText": "let s = s.nfkd().collect::<String>();"}]}),
    U(A, 8, {"sessionUpdate": "tool_call", "toolCallId": "t3", "title": "Read Cargo.toml", "kind": "read", "status": "completed",
        "locations": [{"path": "/tmp/demo/Cargo.toml"}], "rawInput": {"path": "/tmp/demo/Cargo.toml"}}),
    U(A, 9, {"sessionUpdate": "goal_updated", "goal": "x"}, method="_x.ai/session/update"),
    U(A, 9, {"sessionUpdate": "plan", "entries": []}),
    U(A, 10, chunk("agent_message_chunk", "Done.")),
], partial='{"timestamp":1796112011,"method":"session/upd')
write(demo + A + "/chat_history.jsonl", '{"role":"user"}\n')
write(demo + A + "/summary.json.lock", "")
write(demo + A + "/mystery_v3.bin", "x")

# B: hashed project dir (path > 255 bytes) with .cwd; worktree session of an orphan project.
long = "/nonexistent/" + "deep/" * 60 + "repo"
hashed = "nonexistent-deep-deep-0123456789abcdef/"
write(hashed + ".cwd", long)
summary(hashed + B + "/summary.json", info={"id": B, "cwd": long}, created_at="2026-12-02T08:00:00Z",
    updated_at="2026-12-02T08:05:00Z", current_model_id="grok-4.6", session_kind="worktree",
    source_workspace_dir="/nonexistent/old-repo")
jsonl(hashed + B + "/updates.jsonl", [U(B, 86400 + 60, chunk("user_message_chunk", "Bump the tokio version")), "{oops"])

# C: subagent of A.
summary(demo + C + "/summary.json", info={"id": C, "cwd": "/tmp/demo"}, created_at="2026-12-01T08:03:00Z",
    updated_at="2026-12-01T08:04:00Z", current_model_id="grok-build", session_kind="subagent", parent_session_id=A)
jsonl(demo + C + "/updates.jsonl", [U(C, 200, chunk("user_message_chunk", "Find every caller of slugify")),
    U(C, 210, chunk("agent_message_chunk", "Three callers in src/routes."))])

# D: a session folder without updates.jsonl (a different layout).
summary(demo + D + "/summary.json", info={"id": D, "cwd": "/tmp/demo"}, created_at="2026-12-01T09:00:00Z")

# E: a Windows project, no cwd in the summary: decoded from the folder name.
summary("C%3A%5Cwork%5Capp/" + E + "/summary.json", info={"id": E}, created_at="2026-12-03T08:00:00Z")
jsonl("C%3A%5Cwork%5Capp/" + E + "/updates.jsonl", [U(E, 2 * 86400 + 5, chunk("user_message_chunk", "Port the installer to winget"))])

write("session_search.sqlite", "")
