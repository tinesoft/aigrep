"""Writes the Cursor fixture (synthetic, shaped like Cursor 3.33 and the `agent` CLI; see
.scratch/aigrep/research/harness-store-cursor.md). Run from crates/aigrep-core/tests/fixtures/cur:
python3 make.py"""
import hashlib, json, os, shutil

T0 = 1764500000000  # 2025-11-30T10:53:20Z
t = lambda m: T0 + m * 60000
CUR = "home/.cursor"
USER = "home/.config/Cursor/User"

def j(v): return json.dumps(v, separators=(",", ":"))

def write(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", newline="\n") as f: f.write(text)

def q(v):
    if v is None: return "NULL"
    if isinstance(v, int): return str(v)
    if isinstance(v, bytes): return "X'" + v.hex() + "'"
    if not isinstance(v, str): v = j(v)
    return "'" + v.replace("'", "''") + "'"

def ins(table, *rows):
    return "".join(f"INSERT INTO {table} VALUES ({', '.join(q(c) for c in r)});\n" for r in rows)

def jsonl(path, lines, tail=""):
    write(path, "\n".join(l if isinstance(l, str) else j(l) for l in lines) + "\n" + tail)

def user(text, when="Sunday, Nov 30, 2025, 2:54 AM (UTC-8)"):
    return {"role": "user", "message": {"content": [{"type": "text", "text":
        f"<timestamp>{when}</timestamp>\n<open_and_recently_viewed_files>\nsrc/queue.ts\n</open_and_recently_viewed_files>\n<user_query>\n{text}\n</user_query>"}]}}

def agent(*content):
    return {"role": "assistant", "message": {"content": list(content)}}

text = lambda s: {"type": "text", "text": s}
tool = lambda name, **inp: {"type": "tool_use", "name": name, "input": inp}

shutil.rmtree("home", ignore_errors=True)
C1 = "c0000000-0000-4000-8000-000000000001"
C2 = "c0000000-0000-4000-8000-000000000002"
C3 = "c0000000-0000-4000-8000-000000000003"
C4 = "c0000000-0000-4000-8000-000000000004"
S1 = "50000000-0000-4000-8000-000000000001"
K1 = "c1100000-0000-4000-8000-000000000001"
APP = "home-dev-code-mobile-app"

# --- A. agent transcripts ---------------------------------------------------------------------
P = f"{CUR}/projects/{APP}/agent-transcripts"
jsonl(f"{P}/{C1}.jsonl", [
    user("Why does the offline queue drop writes?"),
    agent(text("[REDACTED]"), text("Let me read the queue."), tool("read_file", target_file="src/queue.ts")),
    agent(text("It never persists before flush:\n\n```ts\nawait store.persist(queue);\n```"),
          tool("edit_file", target_file="src/queue.ts", code_edit="await store.persist(queue);")),
    agent(tool("run_terminal_cmd", command="npm test -- queue", is_background=False)),
    user("Thanks", when="Sunday, Nov 30, 2025, 3:01 AM (UTC-8)"),
    "{not json",
    agent(text("Glad it works.")),
], tail='{"role":"assistant","mess')
# Nested layout, a subagent, and no workspace mapping: the project comes from the slug.
jsonl(f"{P}/{C2}/{C2}.jsonl", [user("Plan the sync retry backoff"), agent(text("Spawning an explorer."))])
jsonl(f"{P}/{C2}/subagents/{S1}.jsonl", [user("Find every retry call site"), agent(tool("grep_search", query="retry("))])
write(f"{P}/legacy-chat.txt", "user: an old free-text transcript\nassistant: not parsed\n")
jsonl(f"{CUR}/projects/home-dev-code-api/agent-transcripts/{C3}.jsonl", [
    user("Paginate the orders endpoint", when="Monday, Dec 1, 2025, 9:15 PM (UTC+5:30)"),
    agent(text("Added cursor pagination."))])
jsonl(f"{CUR}/projects/tmp-scratch/agent-transcripts/{C4}.jsonl", [
    {"role": "user", "message": {"content": "<timestamp>Monday, Dec 1, 2025, 10:00 AM (UTC)</timestamp>\nA bare prompt with no query wrapper"}}, agent(text("Sure."))])
# The CLI writes a transcript too; its store.db copy wins.
jsonl(f"{CUR}/projects/home-dev-code-cli-tool/agent-transcripts/{K1}.jsonl", [
    user("TRANSCRIPT copy of the verbose flag request"), agent(text("Adding it."))])

# --- B. globalStorage/state.vscdb (WAL), C. workspaceStorage ----------------------------------
KV = "CREATE TABLE ItemTable (key TEXT UNIQUE ON CONFLICT REPLACE, value BLOB);\nCREATE TABLE cursorDiskKV (key TEXT UNIQUE ON CONFLICT REPLACE, value BLOB);\n"
sql = "PRAGMA journal_mode=WAL;\n" + KV + ins("cursorDiskKV",
    (f"composerData:{C1}", {"_v": 3, "composerId": C1, "name": "Offline queue drops", "createdAt": t(0),
                            "lastUpdatedAt": t(9), "modelConfig": {"modelName": "claude-4.5-sonnet-thinking"},
                            "fullConversationHeadersOnly": [{"bubbleId": "b1", "type": 1}]}),
    (f"bubbleId:{C1}:b1", {"type": 1, "text": "Why does the offline queue drop writes?", "createdAt": t(0)}),
    (f"composerData:{C3}", {"_v": 3, "composerId": C3, "name": "Orders pagination", "createdAt": t(1000)}),
    ("agentKv:blob:deadbeef", "not json"))
write(f"{USER}/globalStorage/state.vscdb.sql", sql)
wsa = f"{USER}/workspaceStorage/aaaa1111"
write(f"{wsa}/workspace.json", j({"folder": "file:///home/dev/code/mobile-app"}))
write(f"{wsa}/state.vscdb.sql", KV + ins("ItemTable", ("composer.composerData", {"allComposers": [{"composerId": C1}]})))
wsb = f"{USER}/workspaceStorage/bbbb2222"
write(f"{wsb}/workspace.json", j({"folder": "vscode-remote://wsl%2Bubuntu/home/dev/code/api"}))
write(f"{wsb}/state.vscdb.sql", KV + ins("ItemTable", ("composer.composerHeaders", {"allComposers": [{"composerId": C3, "name": "x"}]})))

# --- D. CLI store.db --------------------------------------------------------------------------
def varint(n):
    out = b""
    while True:
        b = n & 0x7F; n >>= 7
        out += bytes([b | (0x80 if n else 0)])
        if not n: return out

def field(num, wt, payload):
    key = varint(num << 3 | wt)
    if wt == 0: return key + varint(payload)
    return key + varint(len(payload)) + payload

def root(ids, ms):
    body = b"".join(field(1, 2, bytes.fromhex(i)) for i in ids)
    return body + field(9, 2, b"file:///home/dev/code/cli-tool") + field(26, 0, ms)

msgs = [
    {"role": "system", "content": "You are an agent."},
    {"role": "user", "content": "<user_query>\nAdd a --verbose flag\n</user_query>"},
    {"role": "assistant", "content": [{"type": "reasoning", "text": "Flags live in cli.rs."},
                                      {"type": "text", "text": "Adding it."},
                                      {"type": "tool-call", "toolCallId": "t1", "toolName": "Shell", "args": {"command": "cargo build"}}]},
    {"role": "tool", "content": [{"type": "tool-result", "toolCallId": "t1", "toolName": "Shell", "result": "Finished dev profile"}]},
    {"role": "assistant", "content": "Summary of earlier turns", "providerOptions": {"cursor": {"isSummary": True}}},
    {"role": "assistant", "content": [{"type": "text", "text": "Done: `--verbose` prints each step."}]},
]
blobs = [j(m).encode() for m in msgs]
ids = [hashlib.sha256(b).hexdigest() for b in blobs]
meta = {"agentId": K1, "latestRootBlobId": "", "name": "Verbose flag", "mode": "agent",
        "createdAt": t(2000), "lastUsedModel": "gpt-5.5"}
r1, r2 = root(ids[:4], t(2001)), root([ids[4], ids[5]], t(2003))
sql = "CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT);\nCREATE TABLE blobs (id TEXT PRIMARY KEY, data BLOB);\n"
sql += ins("meta", ("0", j(meta).encode().hex()))
sql += ins("blobs", *[(i, b) for i, b in zip(ids[:4], blobs[:4])], (hashlib.sha256(r1).hexdigest(), r1),
           *[(i, b) for i, b in zip(ids[4:], blobs[4:])], (hashlib.sha256(r2).hexdigest(), r2))
write(f"{CUR}/chats/0f0e0d0c/{K1}/store.db.sql", sql)
