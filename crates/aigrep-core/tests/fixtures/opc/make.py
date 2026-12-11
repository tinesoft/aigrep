"""Writes the opencode fixture: SQL dumps (materialised into .db files by the tests) and the
legacy JSON storage tree. Run from crates/aigrep-core/tests/fixtures/opc: python3 make.py"""
import json, os

DATA = "home/.local/share/opencode"
P = "/home/user/proj"
T0 = 1764500000000  # 2025-11-30T10:53:20Z

def q(v):
    if v is None: return "NULL"
    if isinstance(v, (int, float)): return str(v)
    if not isinstance(v, str): v = json.dumps(v, separators=(",", ":"))
    return "'" + v.replace("'", "''") + "'"

def ins(table, *rows):
    return "".join(f"INSERT INTO {table} VALUES ({', '.join(q(c) for c in r)});\n" for r in rows)

SCHEMA = """CREATE TABLE migration (id TEXT PRIMARY KEY, time_completed INTEGER);
CREATE TABLE project (id TEXT PRIMARY KEY, worktree TEXT NOT NULL, vcs TEXT, name TEXT, time_created INTEGER, time_updated INTEGER);
CREATE TABLE session (id TEXT PRIMARY KEY, project_id TEXT NOT NULL, parent_id TEXT, slug TEXT, directory TEXT NOT NULL, title TEXT, version TEXT, time_created INTEGER NOT NULL, time_updated INTEGER NOT NULL, time_archived INTEGER);
CREATE TABLE message (id TEXT PRIMARY KEY, session_id TEXT NOT NULL, time_created INTEGER NOT NULL, time_updated INTEGER NOT NULL, data TEXT NOT NULL);
CREATE TABLE part (id TEXT PRIMARY KEY, message_id TEXT NOT NULL, session_id TEXT NOT NULL, time_created INTEGER NOT NULL, time_updated INTEGER NOT NULL, data TEXT NOT NULL);
"""
SCHEMA_V2 = """CREATE TABLE session_v2 (id TEXT PRIMARY KEY, project_id TEXT NOT NULL, parent_id TEXT, fork_session_id TEXT, slug TEXT, directory TEXT NOT NULL, path TEXT, title TEXT, version TEXT, model TEXT, agent TEXT, time_created INTEGER NOT NULL, time_updated INTEGER NOT NULL, time_archived INTEGER);
CREATE TABLE session_message (id TEXT PRIMARY KEY, session_id TEXT NOT NULL, type TEXT NOT NULL, seq INTEGER NOT NULL, time_created INTEGER NOT NULL, time_updated INTEGER NOT NULL, data TEXT NOT NULL);
CREATE TABLE session_part (message_id TEXT NOT NULL, session_id TEXT NOT NULL, ordinal INTEGER NOT NULL, type TEXT NOT NULL, call_id TEXT, data TEXT NOT NULL);
"""
t = lambda m: T0 + m * 60000
MODEL = {"id": "claude-sonnet-5", "providerID": "anthropic"}

sql = "-- opencode.db as v2.5 leaves it: v1 tables migrated in place into the v2 tables.\nPRAGMA journal_mode=WAL;\n" + SCHEMA + SCHEMA_V2
sql += ins("migration", ("20260127222353_familiar_lady_ursula", t(0)), ("20261029002625_session_part", t(0)))
sql += ins("project", ("prj_shop", f"{P}/shop", "git", "shop", t(0), t(0)))
# L2 sessions
sql += ins("session_v2",
    ("ses_A", "prj_shop", None, None, "slow-checkout", f"{P}/shop", "", "Slow checkout", "2.5.1", MODEL, "build", t(0), t(9), None),
    ("ses_B", "prj_shop", None, None, "cart-rounding", "", "", "Cart rounding", "2.0.0", MODEL, "build", t(20), t(23), None),
    ("ses_C", "prj_shop", "ses_B", None, "explore", f"{P}/shop", "", "Explore cart", "2.0.0", MODEL, "explore", t(21), t(22), None),
    ("ses_D", "prj_shop", None, None, "gone", f"{P}/gone", "", "Orphaned", "2.5.1", MODEL, "build", t(30), t(31), None),
)
sql += ins("session_message",
    ("msg_A1", "ses_A", "user", 1, t(1), t(1), {"text": "Why is checkout slow?", "files": []}),
    ("msg_A2", "ses_A", "synthetic", 2, t(1), t(1), {"text": "<system-reminder>ignore</system-reminder>"}),
    ("msg_A3", "ses_A", "assistant", 3, t(2), t(5), {"model": MODEL}),
    ("msg_A4", "ses_A", "shell", 4, t(6), t(6), {"command": "git diff --stat", "output": {"output": "1 file changed"}, "exit": 0}),
    ("msg_A5", "ses_A", "assistant", 5, t(9), t(9), "{not json"),
    ("msg_B1", "ses_B", "user", 1, t(20), t(20), {"text": "Round the cart total once"}),
    ("msg_B2", "ses_B", "assistant", 2, t(23), t(23), {"model": {"id": "gpt-5.5", "providerID": "openai"},
        "content": [{"type": "text", "text": "Done: the total rounds once."}]}),
    ("msg_C1", "ses_C", "user", 1, t(21), t(21), {"text": "Find where the cart total is computed"}),
    ("msg_C2", "ses_C", "assistant", 2, t(22), t(22), {"model": MODEL, "content": [{"type": "text", "text": "In src/cart.rs."}]}),
    ("msg_D1", "ses_D", "user", 1, t(30), t(30), {"text": "Scaffold the gone service"}),
)
sql += ins("session_part",
    ("msg_A3", "ses_A", 0, "reasoning", None, {"text": "thinking about checkout"}),
    ("msg_A3", "ses_A", 1, "text", None, {"text": "Profiling the checkout query."}),
    ("msg_A3", "ses_A", 2, "tool", "call_1", {"name": "shell", "state": {"status": "completed", "input": {"command": "cargo bench checkout"},
        "content": [{"type": "text", "text": "checkout  41 ms"}]}}),
    ("msg_A3", "ses_A", 3, "tool", "call_2", {"name": "read", "state": {"status": "completed", "input": {"path": f"{P}/shop/src/cart.rs"}}}),
    ("msg_A3", "ses_A", 4, "tool", "call_3", {"name": "edit", "state": {"status": "completed", "input": {"path": f"{P}/shop/src/cart.rs"},
        "metadata": {"files": [{"file": f"{P}/shop/src/cart.rs", "patch": "@@ -1 +1 @@\n-for item in items { query(item) }\n+query_all(items)"}]}}}),
    ("msg_A3", "ses_A", 5, "text", None, {"text": "Batch the queries:\n\n```rust\nquery_all(items)\n```"}),
)
# L1 rows: ses_A (already migrated, older text) and ses_E (not migrated yet)
sql += ins("session",
    ("ses_A", "prj_shop", None, "slow-checkout", f"{P}/shop", "Slow checkout", "1.19.6", t(0), t(3), None),
    ("ses_E", "prj_shop", None, "legacy-tests", f"{P}/shop", "Legacy tests", "1.19.6", t(40), t(44), None),
)
sql += ins("message",
    ("msg_A1", "ses_A", t(1), t(1), {"role": "user", "time": {"created": t(1)}}),
    ("msg_E1", "ses_E", t(40), t(40), {"role": "user", "time": {"created": t(40)}}),
    ("msg_E2", "ses_E", t(41), t(44), {"role": "assistant", "modelID": "claude-opus-5", "providerID": "anthropic", "time": {"created": t(41), "completed": t(44)}}),
)
sql += ins("part",
    ("prt_A1", "msg_A1", "ses_A", t(1), t(1), {"type": "text", "text": "STALE v1 copy of the checkout question"}),
    ("prt_E1", "msg_E1", "ses_E", t(40), t(40), {"type": "text", "text": "Make the flaky payment test pass"}),
    ("prt_E2", "msg_E1", "ses_E", t(40), t(40), {"type": "text", "text": "<file>a.ts</file>", "synthetic": True}),
    ("prt_E3", "msg_E2", "ses_E", t(41), t(41), {"type": "step-start"}),
    ("prt_E4", "msg_E2", "ses_E", t(42), t(42), {"type": "tool", "tool": "bash", "callID": "c1", "state": {"status": "completed",
        "input": {"command": "npm test payment"}, "output": "3 passing"}}),
    ("prt_E5", "msg_E2", "ses_E", t(43), t(43), {"type": "tool", "tool": "edit", "callID": "c2", "state": {"status": "completed",
        "input": {"filePath": f"{P}/shop/test/payment.test.ts"}, "output": "", "metadata": {"diff": "@@ -3 +3 @@\n-await sleep(10)\n+await clock.tick(10)"}}}),
    ("prt_E6", "msg_E2", "ses_E", t(44), t(44), {"type": "text", "text": "The payment test no longer sleeps."}),
    ("prt_E7", "msg_E2", "ses_E", t(44), t(44), {"type": "step-finish"}),
)
os.makedirs(DATA, exist_ok=True)
open(f"{DATA}/opencode.db.sql", "w").write(sql)
open(f"{DATA}/opencode-canary.db.sql", "w").write("-- a channel database from a future opencode with an unknown schema\nCREATE TABLE conversations (id TEXT PRIMARY KEY);\n")

# L0 legacy JSON storage: ses_A (stale copy) and ses_F (JSON only)
def wj(path, obj):
    p = f"{DATA}/storage/{path}.json"; os.makedirs(os.path.dirname(p), exist_ok=True)
    open(p, "w").write(json.dumps(obj, indent=2) + "\n")
wj("session/prj_shop/ses_A", {"id": "ses_A", "projectID": "prj_shop", "directory": f"{P}/shop", "title": "Slow checkout", "version": "1.1.60", "time": {"created": t(0), "updated": t(2)}})
wj("message/ses_A/msg_A1", {"id": "msg_A1", "sessionID": "ses_A", "role": "user", "time": {"created": t(1)}})
wj("part/msg_A1/prt_A1", {"id": "prt_A1", "messageID": "msg_A1", "sessionID": "ses_A", "type": "text", "text": "STALE json copy of the checkout question"})
wj("session/prj_shop/ses_F", {"id": "ses_F", "projectID": "prj_shop", "directory": f"{P}/shop", "title": "Old JSON era", "version": "1.1.60", "time": {"created": t(-600), "updated": t(-590)}})
wj("message/ses_F/msg_F1", {"id": "msg_F1", "sessionID": "ses_F", "role": "user", "time": {"created": t(-600)}})
wj("part/msg_F1/prt_F1", {"id": "prt_F1", "messageID": "msg_F1", "sessionID": "ses_F", "type": "text", "text": "Explain the webhook retry policy"})
wj("message/ses_F/msg_F2", {"id": "msg_F2", "sessionID": "ses_F", "role": "assistant", "modelID": "claude-sonnet-4", "providerID": "anthropic", "time": {"created": t(-595)}})
wj("part/msg_F2/prt_F3", {"id": "prt_F3", "messageID": "msg_F2", "sessionID": "ses_F", "type": "text", "text": "Webhooks retry with exponential backoff."})
wj("part/msg_F2/prt_F2", {"id": "prt_F2", "messageID": "msg_F2", "sessionID": "ses_F", "type": "tool", "tool": "grep", "state": {"status": "completed", "input": {"pattern": "retry"}, "output": "src/webhook.ts:4"}})
p = f"{DATA}/storage/session/prj_shop/ses_bad.json"
open(p, "w").write('{"id": "ses_bad", "directory":\n')
open(f"{DATA}/storage/migration", "w").write("2")
