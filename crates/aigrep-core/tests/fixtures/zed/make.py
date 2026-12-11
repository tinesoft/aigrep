"""Writes the Zed fixture: home/.local/share/zed/threads/threads.db.sql (materialised into a .db by
the tests). Run from crates/aigrep-core/tests/fixtures/zed: python3 make.py

Blobs with data_type 'zstd' are zstd frames made of raw (stored) blocks: valid zstd that any decoder
reads, written without a zstd library."""
import json, os, struct

DATA = "home/.local/share/zed/threads"
P = "/home/user/proj"

def zstd_raw(data: bytes) -> bytes:
    # magic, frame header (single segment, 4-byte content size), then raw blocks of <= 128 KiB
    out = struct.pack("<I", 0xFD2FB528) + bytes([0xA0]) + struct.pack("<I", len(data))
    chunks = [data[i:i + 131072] for i in range(0, len(data), 131072)] or [b""]
    for n, chunk in enumerate(chunks):
        last = 1 if n == len(chunks) - 1 else 0
        out += (last | (0 << 1) | (len(chunk) << 3)).to_bytes(3, "little") + chunk
    return out

def q(v):
    if v is None: return "NULL"
    if isinstance(v, bytes): return "X'" + v.hex() + "'"
    if isinstance(v, (int, float)): return str(v)
    return "'" + v.replace("'", "''") + "'"

def blob(thread, kind):
    data = json.dumps(thread, separators=(",", ":")).encode()
    return zstd_raw(data) if kind == "zstd" else data

def tool(id, name, value, wrapped=False):
    # Older rows store the input as the JSON value itself, newer ones wrap it ({"type":"json","value":…}).
    return {"ToolUse": {"id": id, "name": name, "raw_input": json.dumps(value),
                        "input": {"type": "json", "value": value} if wrapped else value, "is_input_complete": True, "thought_signature": None}}

def result(id, name, text):
    return {"tool_use_id": id, "tool_name": name, "is_error": False,
            "content": [{"Text": text}], "output": None}

def snapshot(path, branch):
    return {"worktree_snapshots": [{"worktree_path": path,
            "git_state": {"remote_url": None, "head_sha": "abc123", "current_branch": branch, "diff": None}}],
            "timestamp": "2026-11-02T09:00:00Z"}

MODEL = {"provider": "anthropic", "model": "claude-sonnet-5"}

main = {
    "title": "Flaky websocket reconnect", "version": "0.3.0", "updated_at": "2026-11-02T09:20:00Z",
    "model": MODEL, "initial_project_snapshot": snapshot(f"{P}/chat", "fix/reconnect"),
    "detailed_summary": None, "subagent_context": None,
    "messages": [
        {"User": {"id": "u1", "content": [
            {"Text": "Why does the websocket reconnect loop spin?"},
            {"Mention": {"uri": {"File": {"abs_path": f"{P}/chat/src/ws.rs"}}, "content": "fn reconnect() { loop {} }"}}]}},
        {"Agent": {"content": [
            {"Thinking": {"text": "private reasoning", "signature": None}},
            {"Text": "Let me run the tests first."},
            tool("t1", "terminal", {"command": "cargo test ws", "cd": "chat"}),
            tool("t2", "read_file", {"path": "chat/src/ws.rs"}),
            tool("t3", "edit_file", {"path": "chat/src/ws.rs", "mode": "edit", "display_description": "Add backoff to reconnect"}, wrapped=True),
            {"Text": "Added a backoff:\n\n```rust\nsleep(backoff(attempt));\n```\nThat stops the spin."}],
            "tool_results": {
                "t1": result("t1", "terminal", "test ws::reconnect ... FAILED"),
                "t2": result("t2", "read_file", "fn reconnect() { loop {} }"),
                "t3": result("t3", "edit_file", "Edited chat/src/ws.rs")},
            "reasoning_details": None}},
        "Resume",
        {"Compaction": {"Summary": "summary of earlier turns"}},
        {"User": {"id": "u2", "content": [{"Text": "Thanks, ship it"}]}},
    ],
}
sub = {
    "title": "Find reconnect callers", "version": "0.3.0", "updated_at": "2026-11-02T09:10:00Z",
    "model": {"provider": "anthropic", "model": "claude-haiku-5"},
    "subagent_context": {"parent_thread_id": "11111111-aaaa-4aaa-8aaa-111111111111", "depth": 1},
    "messages": [
        {"User": {"id": "s1", "content": [{"Text": "List callers of reconnect"}]}},
        {"Agent": {"content": [{"Text": "Only src/client.rs calls it."}], "tool_results": {}}},
    ],
}
old = {  # a row from before folder_paths existed, stored as plain JSON
    "title": "Old docs question", "version": "0.3.0", "updated_at": "2026-01-05T12:00:00Z",
    "model": None, "initial_project_snapshot": snapshot(f"{P}/docs", "main"),
    "messages": [
        {"User": {"id": "o1", "content": [{"Text": "Summarise the docs folder"}]}},
        {"Agent": {"content": [{"Text": "It holds the user guide."}], "tool_results": {}}},
    ],
}
noproj = {
    "title": "Scratch question", "version": "0.3.0", "updated_at": "2026-03-01T08:00:00Z",
    "messages": [{"User": {"id": "n1", "content": [{"Text": "What is a monad, briefly?"}]}}],
}
future = {"title": "From the future", "version": "9.9.9", "updated_at": "2026-11-03T00:00:00Z", "messages": []}

sql = """-- threads.db as Zed's agent leaves it (crates/agent/src/db.rs): one row per thread.
CREATE TABLE threads (id TEXT PRIMARY KEY, summary TEXT NOT NULL, updated_at TEXT NOT NULL, data_type TEXT NOT NULL, data BLOB NOT NULL, parent_id TEXT, folder_paths TEXT, folder_paths_order TEXT, created_at TEXT);
"""
rows = [
    ("11111111-aaaa-4aaa-8aaa-111111111111", "Flaky websocket reconnect", "2026-11-02T09:20:00Z", "zstd", blob(main, "zstd"),
     None, f"{P}/chat\n{P}/chat-docs", "1,0", "2026-11-02T09:00:00Z"),
    ("22222222-bbbb-4bbb-8bbb-222222222222", "Find reconnect callers", "2026-11-02T09:10:00Z", "zstd", blob(sub, "zstd"),
     "11111111-aaaa-4aaa-8aaa-111111111111", f"{P}/chat", "0", "2026-11-02T09:05:00Z"),
    ("33333333-cccc-4ccc-8ccc-333333333333", "Old docs question", "2026-01-05T12:00:00Z", "json", blob(old, "json"),
     None, None, None, None),
    ("44444444-dddd-4ddd-8ddd-444444444444", "Scratch question", "2026-03-01T08:00:00Z", "json", blob(noproj, "json"),
     None, None, None, "2026-03-01T07:55:00Z"),
    ("55555555-eeee-4eee-8eee-555555555555", "From the future", "2026-11-03T00:00:00Z", "zstd", blob(future, "zstd"),
     None, f"{P}/chat", "0", "2026-11-03T00:00:00Z"),
    ("66666666-ffff-4fff-8fff-666666666666", "Corrupt", "2026-11-04T00:00:00Z", "zstd", b"not zstd at all",
     None, None, None, None),
]
for r in rows:
    sql += f"INSERT INTO threads VALUES ({', '.join(q(c) for c in r)});\n"
os.makedirs(DATA, exist_ok=True)
open(f"{DATA}/threads.db.sql", "w").write(sql)
