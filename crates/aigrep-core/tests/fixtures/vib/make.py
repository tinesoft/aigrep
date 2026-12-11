"""Generates the synthetic Mistral Vibe fixture home (see README). Run: python3 make.py"""
import gzip, hashlib, json, os, shutil

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.join(HERE, "home/.vibe/logs/session")
FORMAT = "mistral.vibe.unified-session-store/v1"
A = "0193b2c3-d4e5-7f60-8a9b-00000000000a"
B = "0193b2c3-d4e5-7f60-8a9b-00000000000b"
C = "0193b2c3-d4e5-7f60-8a9b-00000000000c"
D = "0193b2c3-d4e5-7f60-8a9b-00000000000d"
LEGACY = "0a1b2c3d-0000-4000-8000-000000000001"


def write(path, text):
    path = os.path.join(ROOT, path)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "wb") as f:
        f.write(text if isinstance(text, bytes) else text.encode())


def canon(v):
    return json.dumps(v, sort_keys=True, separators=(",", ":"), ensure_ascii=False)


def ms(minute, second=0):
    # 2026-12-05T14:MM:SSZ in Unix ms
    return (1796479200 + minute * 60 + second) * 1000


def entry(i, type_, minute, **kw):
    return dict(id=f"e{i}", index=i, turn_id="t1", generation_status="complete",
                created_at=ms(minute, i), updated_at=ms(minute, i), type=type_, **kw)


def text(t):
    return [{"type": "text", "text": t}]


def chunk(session, items, gz=False):
    body = canon(items).encode()
    digest = hashlib.sha256(body).hexdigest()
    if gz:
        write(f"unified/{session}/chunks/{digest}.json.gz", gzip.compress(body, mtime=0))
    else:
        write(f"unified/{session}/chunks/{digest}.json", body)
    return digest


def generation(session, gen, entries=None, chunks=None):
    g = f"generations/{gen}"
    state = {"snapshot": {"history": {"entries": [] if chunks else entries}}}
    write(f"unified/{session}/{g}/projection-state.json", canon(state))
    write(f"unified/{session}/{g}/checkpoint.json", canon({"context": {"messages": []}}))
    proj = {"path": f"{g}/projection-state.json", "sha256": "0" * 64}
    if chunks:
        proj["chunks"] = chunks
    manifest = {
        "manifest_version": 1, "checkpoint_version": 1,
        "checkpoint": {"path": f"{g}/checkpoint.json", "sha256": "0" * 64},
        "runtime_state": {"path": f"{g}/runtime-state.json", "sha256": "0" * 64},
        "projection_state": proj,
        "recovery_journal_segment": {"path": "journal/0000000000000009.jsonl", "first_sequence": 9},
        "created_at": "2026-12-05T14:20:00Z", "execution_state": "quiescent",
    }
    write(f"unified/{session}/{g}/manifest.json", canon(manifest))


def current(session, gen, minor=10, **extra):
    cur = {"store_format": FORMAT, "store_format_minor": minor, "session_id": session,
           "generation": gen, "snapshot_sequence": 5, "manifest_sha256": "0" * 64, **extra}
    write(f"unified/{session}/CURRENT", canon(cur))


def meta(session, **kw):
    m = {"session_id": session, "start_time": "2026-12-05T14:00:00+00:00", "end_time": None,
         "git_branch": None, "environment": {"working_directory": "/home/fixture/proj/tok"},
         "title": None, "title_source": "auto", "total_messages": 0, "username": "fixture"}
    m.update(kw)
    return json.dumps(m, indent=2)


shutil.rmtree(os.path.join(HERE, "home"), ignore_errors=True)

# A: every role, transcript in two chunks (one gzipped), plus a stale older generation.
first = [
    entry(1, "message", 0, role="user", content=text("Why is the tokenizer cache cold on every run?")),
    entry(2, "reasoning", 0, summary="look at cache dir", text="..."),
    entry(3, "message", 0, role="assistant", content=text("Checking the cache path.")),
    entry(4, "tool_call", 0, tool_call_id="t1", tool_kind="builtin", name="bash",
          arguments={"command": "ls ~/.cache/tok"}),
    entry(5, "tool_result", 0, tool_call_id="t1", name="bash", result="ls: cannot access '~/.cache/tok'",
          error=None, duration_ms=12),
    entry(6, "tool_call", 0, tool_call_id="t2", tool_kind="builtin", name="read_file",
          arguments={"path": "src/cache.py"}),
    entry(7, "tool_result", 0, tool_call_id="t2", name="read_file", result=None, error=None,
          content=text("CACHE = '/tmp/tok'")),
]
second = [
    entry(8, "file_change", 1, status="applied", changes=[
        {"path": "/home/fixture/proj/tok/src/cache.py", "kind": "modify", "old_path": None,
         "diff": "-CACHE = '/tmp/tok'\n+CACHE = user_cache_dir()"}]),
    entry(9, "checkpoint", 1, checkpoint_kind="model_change", details={"model": "mistral-large"}),
    entry(10, "message", 1, role="assistant",
          content=text("Fixed it:\n```python\nCACHE = user_cache_dir()\n```\nThe cache now persists.")),
    entry(11, "encrypted", 1),
    entry(12, "future_entry_kind", 1, payload={}),
    entry(13, "message", 1, role="context", kind="result", content=text("subagent says hi")),
]
c1 = chunk(A, first)
c2 = chunk(A, second, gz=True)
generation(A, "0000000000000002", chunks=[c1, c2])
generation(A, "0000000000000001", entries=[
    entry(1, "message", 0, role="user", content=text("STALE generation, must not be indexed"))])
current(A, "0000000000000002")
write(f"unified/{A}/meta.json", meta(
    A, end_time="2026-12-05T14:20:00+00:00", git_branch="cache-fix", origin_directory="/home/fixture/proj/tok",
    title="tokenizer cache", config={"active_model": "devstral-2", "model_name": "devstral-2512"},
    total_messages=4))
write(f"unified/{A}/tool-calls.jsonl", "")
write("unified/active/" + A + ".lock", "")

# B: a store minor newer than v3.2.2 reads; C: the coming append-only log layout.
current(B, "0000000000000001", minor=13)
write(f"unified/{B}/meta.json", meta(B))
cur_c = {"store_format": FORMAT, "store_format_minor": 12, "session_id": C, "layout": "log"}
write(f"unified/{C}/CURRENT", canon(cur_c))
write(f"unified/{C}/meta.json", meta(C))

# D: a /branch fork of A, entries inline (no chunks), started in a folder now gone.
generation(D, "0000000000000001", entries=[
    entry(1, "message", 30, role="user", content=text("Try the cache in a gone folder")),
    entry(2, "message", 30, role="assistant", content=text("Moved it.")),
])
current(D, "0000000000000001")
write(f"unified/{D}/meta.json", meta(
    D, start_time="2026-12-05T14:30:00Z", parent_session_id=A,
    origin_directory="/home/fixture/proj/gone", title="cache fork", config={"active_model": "devstral-2"}))

# Legacy 2.x folder: OpenAI-style messages.jsonl, no per-message times, one bad line.
legacy = f"session_20251001_080000_{LEGACY[:8]}"
write(f"{legacy}/meta.json", meta(
    LEGACY, start_time="2025-10-01T08:00:00+00:00", end_time="2025-10-01T08:10:00+00:00",
    git_branch="main", environment={"working_directory": "/home/fixture/proj/cli"},
    title="clap port", total_messages=3))
lines = [
    {"role": "system", "content": "You are Vibe."},
    {"role": "user", "content": "Port the CLI flags to clap", "message_id": "u1"},
    {"role": "assistant", "content": "Using the derive API.", "tool_calls": [
        {"id": "c1", "type": "function", "function": {"name": "bash", "arguments": "{\"command\": \"cargo add clap\"}"}},
        {"id": "c2", "type": "function", "function": {"name": "grep", "arguments": "{\"pattern\": \"getopts\"}"}}]},
    {"role": "tool", "tool_call_id": "c1", "name": "bash", "content": "Adding clap v4"},
    {"role": "tool", "tool_call_id": "c2", "name": "grep", "content": "src/main.rs:3"},
    {"role": "user", "content": "<context>injected</context>", "injected": True},
    {"role": "assistant", "content": "Done:\n```rust\n#[derive(Parser)]\nstruct Args {}\n```"},
]
body = "\n".join(json.dumps(l) for l in lines[:4]) + "\n{broken\n" + "\n".join(json.dumps(l) for l in lines[4:]) + "\n"
write(f"{legacy}/messages.jsonl", body)

# Siblings that are not sessions.
write("../vibe.log", "app log\n")
write("../../vibehistory", "Port the CLI flags to clap\n")
