"""Writes the goose fixture: home/.local/share/goose/sessions/ with sessions.db.sql (materialised into
a .db by the tests) and legacy JSONL files. Run from crates/aigrep-core/tests/fixtures/gse: python3 make.py"""
import json, os

DATA = "home/.local/share/goose/sessions"
P = "/home/user/proj"
T0 = 1762000000  # 2025-11-01T12:26:40Z

def q(v):
    if v is None: return "NULL"
    if isinstance(v, bool): return "1" if v else "0"
    if isinstance(v, (int, float)): return str(v)
    if not isinstance(v, str): v = json.dumps(v, separators=(",", ":"))
    return "'" + v.replace("'", "''") + "'"

def ins(table, cols, *rows):
    return "".join(f"INSERT INTO {table} ({cols}) VALUES ({', '.join(q(c) for c in r)});\n" for r in rows)

text = lambda s: {"type": "text", "text": s}
def req(id, name, args):
    return {"type": "toolRequest", "id": id, "toolCall": {"status": "success", "value": {"name": name, "arguments": args}}}
def resp(id, out):
    return {"type": "toolResponse", "id": id,
            "toolResult": {"status": "success", "value": {"content": [{"type": "text", "text": out}], "isError": False}}}
def meta(visible=True, model=None):
    m = {"userVisible": visible, "agentVisible": True}
    if model: m["inference"] = {"provider": "anthropic", "requestedModel": model, "resolvedModel": model + "-20261001"}
    return m

SCHEMA = """CREATE TABLE schema_version (version INTEGER PRIMARY KEY, applied_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP);
CREATE TABLE sessions (id TEXT PRIMARY KEY, name TEXT NOT NULL DEFAULT '', description TEXT NOT NULL DEFAULT '', user_set_name BOOLEAN DEFAULT FALSE, session_type TEXT NOT NULL DEFAULT 'user', working_dir TEXT NOT NULL, created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP, updated_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP, extension_data TEXT DEFAULT '{}', total_tokens INTEGER, input_tokens INTEGER, output_tokens INTEGER, accumulated_cost REAL, schedule_id TEXT, recipe_json TEXT, user_recipe_values_json TEXT, provider_name TEXT, model_config_json TEXT, goose_mode TEXT, archived_at TIMESTAMP, project_id TEXT, parent_session_id TEXT);
CREATE TABLE messages (id INTEGER PRIMARY KEY AUTOINCREMENT, message_id TEXT, session_id TEXT NOT NULL REFERENCES sessions(id), role TEXT NOT NULL, content_json TEXT NOT NULL, created_timestamp INTEGER NOT NULL, timestamp TIMESTAMP DEFAULT CURRENT_TIMESTAMP, tokens INTEGER, metadata_json TEXT);
"""
S = "id, name, description, session_type, working_dir, created_at, updated_at, provider_name, model_config_json, parent_session_id"
M = "message_id, session_id, role, content_json, created_timestamp, metadata_json"
t = lambda m: T0 + m * 60
SON = "claude-sonnet-5"

sql = "-- sessions.db as goose 1.63 leaves it (schema 18, WAL).\nPRAGMA journal_mode=WAL;\n" + SCHEMA
sql += "INSERT INTO schema_version (version) VALUES (18);\n"
sql += ins("sessions", S,
    ("20251101_1", "Fix pagination", "", "user", f"{P}/api", "2025-11-01 12:26:40", "2025-11-01 13:00:00", "anthropic", {"model_name": SON}, None),
    ("20251101_2", "", "Rename the config loader", "user", f"{P}/old", "2025-11-01 14:00:00", "2025-11-01 14:10:00", "openai", {"model_name": "gpt-5.5"}, None),
    ("20251101_3", "Find page callers", "", "sub_agent", f"{P}/api", "2025-11-01 12:30:00", "2025-11-01 12:31:00", "anthropic", {"model_name": "claude-haiku-5"}, "20251101_1"),
    ("20251101_4", "hidden helper", "", "hidden", f"{P}/api", "2025-11-01 12:40:00", "2025-11-01 12:40:00", None, None, None),
    # the legacy session imported when this database was created (same id as its .jsonl)
    ("20250325_200615", "", "Explain the retry queue", "user", f"{P}/queue", "2025-03-25 20:06:15", "2025-03-25 20:10:00", None, None, None),
)
sql += ins("messages", M,
    ("m1", "20251101_1", "user", [text("Why does pagination skip the last page?")], t(0), meta()),
    ("m2", "20251101_1", "assistant", [{"type": "thinking", "thinking": "hmm", "signature": "s"}, text("Let me run the tests."),
        req("c1", "developer__shell", {"command": "cargo test page"})], t(1), meta(model=SON)),
    ("m3", "20251101_1", "user", [resp("c1", "test page::last ... FAILED")], t(1), meta()),
    ("m4", "20251101_1", "assistant", [req("c2", "developer__edit", {"path": f"{P}/api/src/page.rs", "before": "n / size", "after": "n.div_ceil(size)"}),
        req("c3", "developer__write", {"path": f"{P}/api/tests/page.rs", "content": "#[test] fn last_page() {}"})], t(2), meta(model=SON)),
    ("m5", "20251101_1", "user", [resp("c2", "edited"), resp("c3", "written")], t(2), meta()),
    ("m6", "20251101_1", "user", [text("COMPACTED SUMMARY of earlier turns")], t(3), meta(visible=False)),
    ("m7", "20251101_1", "assistant", [text("Fixed with a ceiling division:\n\n```rust\nn.div_ceil(size)\n```")], t(4), meta(model=SON)),
    ("n1", "20251101_2", "user", [text("Rename load_cfg to load_config")], t(94), None),
    ("n2", "20251101_2", "assistant", [req("d1", "developer__text_editor", {"command": "str_replace", "path": f"{P}/old/src/cfg.rs", "old_str": "fn load_cfg", "new_str": "fn load_config"}),
        req("d2", "developer__text_editor", {"command": "view", "path": f"{P}/old/src/main.rs"}),
        req("d3", "linear__search", {"query": "config loader"})], t(95), None),
    ("n3", "20251101_2", "user", [resp("d1", "ok"), resp("d2", "fn main() { load_cfg() }"), resp("d3", "LIN-42 config loader")], t(95), None),
    ("s1", "20251101_3", "user", [text("List callers of paginate")], t(4), None),
    ("s2", "20251101_3", "assistant", [text("Only src/api.rs calls paginate.")], t(5), meta(model="claude-haiku-5")),
    ("h1", "20251101_4", "user", [text("hidden helper prompt")], t(14), None),
    ("q1", "20250325_200615", "user", [text("Explain the retry queue")], 1742933175, None),
    ("q2", "20250325_200615", "assistant", [text("It retries with exponential backoff.")], 1742933200, None),
)
os.makedirs(DATA, exist_ok=True)
open(f"{DATA}/sessions.db.sql", "w").write(sql)

def jsonl(name, meta_line, msgs, extra=""):
    lines = [json.dumps(meta_line)] + [json.dumps(m) for m in msgs]
    open(f"{DATA}/{name}.jsonl", "w").write("\n".join(lines) + "\n" + extra)

# The legacy copy of the imported session: an older, shorter transcript.
jsonl("20250325_200615", {"working_dir": f"{P}/queue", "description": "Explain the retry queue", "message_count": 1},
      [{"id": "a", "role": "user", "created": 1742933175, "content": [text("STALE legacy copy of the retry queue question")]}])
# A legacy session never imported (the database was created before it was written... or it was moved in).
jsonl("20250320_101500", {"working_dir": "", "description": "Draft release notes", "message_count": 2},
      [{"id": "a", "role": "user", "created": 1742465700, "content": [text("Draft the release notes for v2")]},
       {"id": "b", "role": "assistant", "created": 1742465760, "content": [text("Here is a draft of the notes."),
            req("x", "developer__shell", {"command": "git log --oneline v1..HEAD"})]},
       {"id": "c", "role": "user", "created": 1742465761, "content": [resp("x", "abc123 add export")]}],
      extra="{broken line\n")
