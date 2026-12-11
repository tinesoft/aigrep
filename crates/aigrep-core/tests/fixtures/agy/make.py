"""Writes the Antigravity fixture under home/.gemini/: transcripts, SQLite step stores (as SQL dumps,
materialised into .db files by the tests) and legacy encrypted .pb files (random bytes).
Run from crates/aigrep-core/tests/fixtures/agy: python3 make.py"""
import json, os, random

G = "home/.gemini"
P = "/home/user/proj"
T0 = 1764500000  # 2025-11-30T10:53:20Z
rnd = random.Random(22)

def uid(n): return f"0a9e1c2d-0000-4000-8000-{n:012x}"
def iso(m): import datetime; return datetime.datetime.fromtimestamp(T0 + m * 60, datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")

def write(path, data, mode="w"):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, mode) as f: f.write(data)

def jsonl(rows, tail=""):
    return "".join(json.dumps(r) + "\n" for r in rows) + tail

# --- protobuf encoding -------------------------------------------------------
def varint(n):
    out = b""
    while True:
        b = n & 0x7F; n >>= 7
        if n: out += bytes([b | 0x80])
        else: return out + bytes([b])
def fv(f, n): return varint(f << 3) + varint(n)
def fb(f, data):
    if isinstance(data, str): data = data.encode()
    return varint(f << 3 | 2) + varint(len(data)) + data
def ts(m): return fb(5, fb(1, fv(1, T0 + m * 60) + fv(2, 500)))
def hexq(b): return "X'" + b.hex() + "'"

def db_sql(steps, uri, wal=True):
    sql = "PRAGMA journal_mode=WAL;\n" if wal else ""
    sql += "CREATE TABLE trajectory_meta (trajectory_id TEXT, cascade_id TEXT);\n"
    sql += "CREATE TABLE trajectory_metadata_blob (id TEXT PRIMARY KEY, data BLOB);\n"
    sql += "CREATE TABLE steps (idx INTEGER PRIMARY KEY, step_type INTEGER NOT NULL, step_payload BLOB);\n"
    if uri:
        sql += f"INSERT INTO trajectory_metadata_blob VALUES ('main', {hexq(fv(2, 3) + fb(7, uri))});\n"
    for i, (t, payload) in enumerate(steps):
        sql += f"INSERT INTO steps VALUES ({i}, {t}, {hexq(payload)});\n"
    return sql

# --- CLI root: transcript-backed session (A) and a .db-only session (B) ------
cli = f"{G}/antigravity-cli"
A, B, C, D, E, F = (uid(n) for n in range(0xA, 0x10))
write(f"{cli}/brain/{A}/.system_generated/logs/transcript_full.jsonl", jsonl([
    {"step_index": 0, "type": "USER_INPUT", "source": "USER_EXPLICIT", "status": "DONE", "created_at": iso(0),
     "content": "<USER_REQUEST>\nWhy does the tile cache miss on zoom?\n</USER_REQUEST>\n<ADDITIONAL_METADATA>Active document: file:///home/user/proj/maps/src/cache.rs</ADDITIONAL_METADATA>"},
    {"step_index": 1, "type": "PLANNER_RESPONSE", "status": "DONE", "created_at": iso(1),
     "response": "The key ignores the zoom level. Include it:\n```rust\nlet key = (x, y, zoom);\n```\nThen rerun the tests.",
     "toolCalls": [
        {"name": "run_command", "args": {"CommandLine": "cargo test tile_cache", "Cwd": f"{P}/maps"}},
        {"name": "replace_file_content", "argumentsJson": json.dumps({"TargetFile": f"{P}/maps/src/cache.rs", "ReplacementContent": "let key = (x, y, zoom);"})},
        {"name": "view_file", "args": {"AbsolutePath": f"{P}/maps/src/lib.rs"}},
     ]},
    {"step_index": 2, "type": "SYSTEM_MESSAGE", "created_at": iso(2), "content": "system noise, not indexed"},
    {"step_index": 3, "type": "GENERIC", "created_at": iso(2), "content": "test tile_cache ... ok"},
    {"step_index": 4, "type": "CORTEX_STEP_TYPE_PLANNER_RESPONSE", "createdAt": iso(3), "content": "Fixed: zoom is part of the cache key."},
], tail='{"step_index": 5, "type": "USER_IN'))
# A stale .db copy of A: the transcript wins, so this is never read.
write(f"{cli}/conversations/{A}.db.sql", db_sql([(14, ts(0) + fb(19, fb(2, "STALE db copy of the tile question")))], f"file://{P}/maps"))
write(f"{cli}/cache/last_conversations.json", json.dumps({f"file://{P}/maps": A}, indent=2) + "\n")

ENC = bytes.fromhex("01be3ef6fb") + bytes(rnd.randrange(256) for _ in range(24))
write(f"{cli}/conversations/{B}.db.sql", db_sql([
    (14, ts(10) + fb(19, fb(2, "Add a retry to the geocoder client"))),
    (15, ts(11) + fb(20, fb(1, "Wrapping the call in a backoff loop:\n```rust\nretry(3, || geocode(q))\n```"))),
    (21, ts(12) + fb(30, fb(1, "run_command") + fb(2, "cargo test geocoder"))),
    (7, ts(12) + fb(4, ENC)),
    (99, ts(12) + fb(1, "unknown step kind")),
    (15, ts(13) + fb(20, fb(8, "Done: the geocoder retries three times."))),
], f"file://{P}/geo"))
# Deleted conversation recreated empty (CLI 1.2.2 bug): no tables.
write(f"{cli}/conversations/{C}.db.sql", "-- empty, schema-less database\n")

# --- app root: transcript.jsonl (A .pb copy is ignored) and an encrypted-only session
app = f"{G}/antigravity"
write(f"{app}/brain/{D}/.system_generated/logs/transcript.jsonl", jsonl([
    {"stepIndex": 0, "type": "USER_INPUT", "createdAt": iso(20),
     "content": "<USER_REQUEST>Summarise the routing ADR</USER_REQUEST>"},
    {"stepIndex": 1, "type": "PLANNER_RESPONSE", "createdAt": iso(21), "response": "Routing uses contraction hierarchies."},
    "not an object",
]))
write(f"{app}/conversations/{D}.pb", bytes(rnd.randrange(256) for _ in range(64)), "wb")
write(f"{app}/conversations/{E}.pb", bytes(rnd.randrange(256) for _ in range(64)), "wb")
write(f"{app}/agyhub_summaries_proto.pb", bytes(rnd.randrange(256) for _ in range(16)), "wb")

# --- legacy IDE root: one encrypted conversation
write(f"{G}/antigravity-ide/conversations/{F}.pb", bytes(rnd.randrange(256) for _ in range(64)), "wb")
