"""Writes the Kilo Code fixture home: the current SQLite store (as SQL text, materialised into
kilo.db by the tests) and a legacy extension task. Run from crates/aigrep-core/tests/fixtures/kil:
python3 make.py"""
import json, os, shutil

P = "/home/user/proj"
T0 = 1764600000000  # 2025-12-01T14:40:00Z
t = lambda m: T0 + m * 60000

if os.path.isdir("home"):
    shutil.rmtree("home")


def write(path, value, raw=False):
    path = os.path.join("home", path)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as f:
        f.write(value if raw else json.dumps(value, indent=1))


def q(v):
    if v is None: return "NULL"
    if isinstance(v, (int, float)): return str(v)
    if not isinstance(v, str): v = json.dumps(v, separators=(",", ":"))
    return "'" + v.replace("'", "''") + "'"


def ins(table, *rows):
    return "".join(f"INSERT INTO {table} VALUES ({', '.join(q(c) for c in r)});\n" for r in rows)


# Kilo's fork of the opencode v1 tables (extra session columns), its v2 projection table
# `session_message` without `session_v2`, and Drizzle's migration log.
SCHEMA = """CREATE TABLE __drizzle_migrations (id INTEGER PRIMARY KEY, hash TEXT NOT NULL, created_at NUMERIC);
CREATE TABLE project (id TEXT PRIMARY KEY, worktree TEXT NOT NULL, vcs TEXT, name TEXT, time_created INTEGER, time_updated INTEGER, sandboxes TEXT);
CREATE TABLE workspace (id TEXT PRIMARY KEY, type TEXT, name TEXT, branch TEXT, directory TEXT, project_id TEXT);
CREATE TABLE session (id TEXT PRIMARY KEY, project_id TEXT NOT NULL, workspace_id TEXT, parent_id TEXT, slug TEXT, directory TEXT NOT NULL, path TEXT, title TEXT, version TEXT, metadata TEXT, cost REAL, agent TEXT, model TEXT, time_created INTEGER NOT NULL, time_updated INTEGER NOT NULL, time_compacting INTEGER, time_archived INTEGER);
CREATE TABLE message (id TEXT PRIMARY KEY, session_id TEXT NOT NULL, time_created INTEGER NOT NULL, time_updated INTEGER NOT NULL, data TEXT NOT NULL);
CREATE TABLE part (id TEXT PRIMARY KEY, message_id TEXT NOT NULL, session_id TEXT NOT NULL, time_created INTEGER NOT NULL, time_updated INTEGER NOT NULL, data TEXT NOT NULL);
CREATE TABLE session_message (id TEXT PRIMARY KEY, session_id TEXT NOT NULL, type TEXT NOT NULL, seq INTEGER NOT NULL, time_created INTEGER NOT NULL, time_updated INTEGER NOT NULL, data TEXT NOT NULL);
CREATE TABLE account (id TEXT PRIMARY KEY, email TEXT);
"""
MODEL = {"id": "kilo-auto", "providerID": "kilo"}
sql = "-- kilo.db as Kilo CLI 7.8 leaves it.\nPRAGMA journal_mode=WAL;\n" + SCHEMA
sql += ins("__drizzle_migrations", (1, "20261122000000_account_server_scoped_key", t(0)))
sql += ins("project", ("prj_inv", f"{P}/invoices", "git", "invoices", t(0), t(0), "[]"))
sql += ins("session",
    ("ses_K1", "prj_inv", None, None, "pdf-export", f"{P}/invoices", "", "PDF export", "7.8.44", "{}", 0.2, "code", MODEL, t(0), t(9), None, None),
    ("ses_K2", "prj_inv", None, "ses_K1", "find-pdf", f"{P}/invoices", "", "Find the pdf code", "7.8.44", "{}", 0.0, "explore", MODEL, t(2), t(3), None, None),
)
U = lambda m, txt: {"role": "user", "time": {"created": t(m)}, "agent": "code", "model": {"providerID": "kilo", "modelID": "kilo-auto"},
                    "editorContext": {"directory": f"{P}/invoices"}}
A = lambda m: {"role": "assistant", "time": {"created": t(m), "completed": t(m)}, "parentID": "x", "modelID": "claude-sonnet-5",
               "providerID": "anthropic", "mode": "code", "agent": "code", "path": {"cwd": f"{P}/invoices", "root": f"{P}/invoices"}}
sql += ins("message",
    ("msg_K1a", "ses_K1", t(1), t(1), U(1, "")),
    ("msg_K1b", "ses_K1", t(4), t(8), A(4)),
    ("msg_K2a", "ses_K2", t(2), t(2), U(2, "")),
    ("msg_K2b", "ses_K2", t(3), t(3), A(3)),
)
sql += ins("part",
    ("prt_1", "msg_K1a", "ses_K1", t(1), t(1), {"type": "text", "text": "Export invoices as PDF"}),
    ("prt_2", "msg_K1a", "ses_K1", t(1), t(1), {"type": "text", "text": "<editor context>", "synthetic": True}),
    ("prt_3", "msg_K1b", "ses_K1", t(4), t(4), {"type": "reasoning", "text": "pdf libs"}),
    ("prt_4", "msg_K1b", "ses_K1", t(5), t(5), {"type": "tool", "callID": "c1", "tool": "bash", "state": {
        "status": "completed", "input": {"command": "npm i pdfkit"}, "output": "added 12 packages"}}),
    ("prt_5", "msg_K1b", "ses_K1", t(6), t(6), {"type": "tool", "callID": "c2", "tool": "edit", "state": {
        "status": "completed", "input": {"filePath": f"{P}/invoices/src/export.ts"},
        "metadata": {"diff": "+import PDFDocument from 'pdfkit';"}}}),
    ("prt_6", "msg_K1b", "ses_K1", t(8), t(8), {"type": "text", "text": "Invoices now export as PDF via pdfkit."}),
    ("prt_7", "msg_K2a", "ses_K2", t(2), t(2), {"type": "text", "text": "Where is the invoice renderer?"}),
    ("prt_8", "msg_K2b", "ses_K2", t(3), t(3), {"type": "text", "text": "In src/render.ts."}),
)
sql += ins("session_message",
    ("sm_1", "ses_K1", "user", 1, t(1), t(1), {"text": "Export invoices as PDF"}),
)
write(".local/share/kilo/kilo.db.sql", sql, raw=True)

# Legacy extension task (Roo-fork JSON, no task history file: that lived in state.vscdb).
L = ".config/Code/User/globalStorage/kilocode.kilo-code/tasks/1764400000000"
ENV = ("<environment_details>\n# Current Time\n2025-11-29\n\n"
       f"# Current Workspace Directory ({P}/invoices) Files\nsrc/\n</environment_details>")
write(f"{L}/ui_messages.json", [
    {"ts": 1764400000000, "type": "say", "say": "text", "text": "Sum the invoice lines in cents"},
    {"ts": 1764400000001, "type": "say", "say": "api_req_started",
     "text": json.dumps({"request": "<task>\nSum the invoice lines in cents\n</task>\n" + ENV})},
    {"ts": 1764400060000, "type": "ask", "ask": "tool", "text": json.dumps(
        {"tool": "appliedDiff", "path": "src/total.ts", "diff": "-sum(lines)\n+sumCents(lines)"})},
    {"ts": 1764400120000, "type": "ask", "ask": "command", "text": "npm test -- total"},
    {"ts": 1764400121000, "type": "say", "say": "command_output", "text": "1 passing"},
    {"ts": 1764400180000, "type": "say", "say": "completion_result", "text": "Totals are summed in integer cents."},
])
write(f"{L}/api_conversation_history.json", [
    {"role": "user", "content": [{"type": "text", "text": "<task>\nSum the invoice lines in cents\n</task>"},
                                 {"type": "text", "text": ENV}], "ts": 1764400000000},
])
