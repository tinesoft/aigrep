"""Writes the Devin fixture: home/.local/share/devin/cli/sessions.db.sql (materialised into a .db by the
tests) and a retired Cascade store that must not be read. Run from crates/aigrep-core/tests/fixtures/dvn:
python3 make.py

Devin does not document its schema; this follows what third-party readers (devinmonitor,
devin-conversations-retriever) query, validated by them through refinery schema version 21."""
import json, os

DATA = "home/.local/share/devin/cli"
P = "/home/user/proj"
T0 = 1788000000  # 2026-08-29T10:40:00Z

def q(v):
    if v is None: return "NULL"
    if isinstance(v, (int, float)): return str(v)
    if not isinstance(v, str): v = json.dumps(v, separators=(",", ":"))
    return "'" + v.replace("'", "''") + "'"

def ins(table, cols, *rows):
    return "".join(f"INSERT INTO {table} ({cols}) VALUES ({', '.join(q(c) for c in r)});\n" for r in rows)

def iso(s): return __import__("datetime").datetime.fromtimestamp(s, __import__("datetime").timezone.utc).strftime("%Y-%m-%dT%H:%M:%S.123456Z")
def msg(role, content, at, model=None, **extra):
    m = {"message_id": f"m{at}", "role": role, "content": content, **extra,
         "metadata": {"created_at": iso(at), **({"generation_model": model} if model else {})}}
    return m
def call(id, name, args, nested=False):
    if nested:  # OpenAI-style, arguments as a JSON string
        return {"id": id, "index": 0, "kind": "function", "function": {"name": name, "arguments": json.dumps(args)}}
    return {"id": id, "index": 0, "kind": "function", "name": name, "arguments": args}

t = lambda m: T0 + m * 60
SON = "claude-sonnet-5"

sql = """-- sessions.db as Devin CLI leaves it (refinery schema 21). WAL, per devinmonitor.
PRAGMA journal_mode=WAL;
CREATE TABLE refinery_schema_history (version INTEGER PRIMARY KEY, name TEXT, applied_on TEXT, checksum TEXT);
CREATE TABLE sessions (id TEXT PRIMARY KEY, working_directory TEXT, backend_type TEXT, model TEXT, agent_mode TEXT, created_at INTEGER NOT NULL, last_activity_at INTEGER NOT NULL, title TEXT, main_chain_id INTEGER, workspace_dirs TEXT, hidden INTEGER NOT NULL DEFAULT 0, metadata TEXT);
CREATE TABLE message_nodes (node_id INTEGER PRIMARY KEY, session_id TEXT NOT NULL, parent_node_id INTEGER, chat_message TEXT NOT NULL, created_at INTEGER NOT NULL, metadata TEXT);
"""
sql += ins("refinery_schema_history", "version, name, applied_on, checksum", (20, "add_workspace_dirs", "2026-08-01", "1"), (21, "add_hidden", "2026-08-20", "2"))
S = "id, working_directory, backend_type, model, agent_mode, created_at, last_activity_at, title, main_chain_id, workspace_dirs, hidden, metadata"
sql += ins("sessions", S,
    ("brisk-otter", f"{P}/billing", "local", SON, "normal", t(0), t(9), "Fix invoice rounding", 7, json.dumps([f"{P}/billing"]), 0, {"total_acu_cost": 0.4}),
    ("calm-heron", f"{P}/billing", "local", SON, "normal", t(20), t(21), "hidden helper", None, None, 1, None),
    ("quiet-lynx", "", "local", "gpt-5.5", "plan", t(30), t(33), None, None, json.dumps([f"{P}/web"]), 0, None),
)
N = "node_id, session_id, parent_node_id, chat_message, created_at, metadata"
sql += ins("message_nodes", N,
    (1, "brisk-otter", None, msg("system", "You are Devin, running inside Devin Desktop.", t(0)), t(0), None),
    (2, "brisk-otter", 1, msg("user", "Invoice totals are off by a cent, fix the rounding", t(1)), t(1), None),
    (3, "brisk-otter", 2, msg("assistant", "Running the invoice tests.", t(2), SON, tool_calls=[call("c1", "exec", {"command": "cargo test invoice"})],
        thinking={"thinking": "private reasoning", "signature": "sig"}), t(2), None),
    (4, "brisk-otter", 3, msg("tool", "test invoice::total ... FAILED", t(3), tool_call_id="c1"), t(3), None),
    (5, "brisk-otter", 4, msg("assistant", "", t(4), SON, tool_calls=[call("c2", "edit", {"file_path": f"{P}/billing/src/invoice.rs",
        "old_string": "lines.map(round).sum()", "new_string": "round(lines.sum())"}, nested=True)]), t(4), None),
    (6, "brisk-otter", 5, msg("tool", "Edited src/invoice.rs", t(5), tool_call_id="c2"), t(5), None),
    (7, "brisk-otter", 6, msg("assistant", "Round once at the end:\n\n```rust\nround(lines.sum())\n```", t(6), SON), t(6), None),
    # an abandoned branch (edited prompt): not on the main chain
    (8, "brisk-otter", 1, msg("user", "ABANDONED branch prompt about invoices", t(1)), t(1), None),
    (9, "calm-heron", None, msg("user", "hidden helper prompt", t(20)), t(20), None),
    (10, "quiet-lynx", None, msg("user", "Plan the web signup page", t(30)), t(30), None),
    (11, "quiet-lynx", 10, msg("assistant", [{"type": "text", "text": "Plan: a form, then validation."}], t(31), "gpt-5.5",
        tool_calls=[call("r1", "read_file", {"path": f"{P}/web/src/signup.tsx"})]), t(31), None),
    (12, "quiet-lynx", 11, msg("tool", "export function Signup() {}", t(32), tool_call_id="r1"), t(32), None),
    (13, "quiet-lynx", 12, "{not json", t(33), None),
)
os.makedirs(DATA, exist_ok=True)
open(f"{DATA}/sessions.db.sql", "w").write(sql)

# The retired Windsurf Cascade store (encrypted protobuf): aigrep never reads it.
os.makedirs("home/.codeium/windsurf/cascade", exist_ok=True)
open("home/.codeium/windsurf/cascade/0e5c1a5e-0000-4000-8000-000000000000.pb", "wb").write(b"\x00cascade sentinel never indexed\x00")
