"""Writes the Copilot VS Code fixture (synthetic, shaped like VS Code 1.110 chat storage; see
.scratch/aigrep/research/harness-store-copilot-vscode.md). Run from
crates/aigrep-core/tests/fixtures/cpv: python3 make.py"""
import json, os, shutil

T0 = 1764500000000  # 2025-11-30T10:53:20Z
t = lambda m: T0 + m * 60000
LINUX = "home/.config/Code/User"                                # Stable, Linux
MAC = "home/Library/Application Support/Code - Insiders/User"   # Insiders, macOS
WIN = "home/AppData/Roaming/Code/User"                          # Stable, Windows

def j(v): return json.dumps(v, separators=(",", ":"))

def write(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", newline="\n") as f: f.write(text)

def q(v):
    if v is None: return "NULL"
    if not isinstance(v, str): v = j(v)
    return "'" + v.replace("'", "''") + "'"

def state_db(path, items):
    sql = "CREATE TABLE ItemTable (key TEXT UNIQUE ON CONFLICT REPLACE, value BLOB);\n"
    sql += "".join(f"INSERT INTO ItemTable VALUES ({q(k)}, {q(v)});\n" for k, v in items)
    write(path + ".sql", sql)

def index(entries):
    return ("chat.ChatSessionStore.index", {"version": 1, "entries": {
        sid: {"sessionId": sid, "title": title, "lastMessageDate": t(9), "isEmpty": False}
        for sid, title in entries}})

def uri(path): return {"$mid": 1, "scheme": "file", "path": path}

def req(rid, m, text, response, model="copilot/gpt-5.5", **extra):
    r = {"requestId": rid, "timestamp": t(m), "message": {"text": text, "parts": []},
         "modelId": model, "response": response, "elapsedMs": 30000, "modelState": {"value": 1}}
    r.update(extra)
    return r

def session(sid, created, requests, version=3, **extra):
    s = {"version": version, "sessionId": sid, "creationDate": t(created), "initialLocation": "panel",
         "responderUsername": "GitHub Copilot", "requests": requests}
    s.update(extra)
    return s

for d in ("home",):
    shutil.rmtree(d, ignore_errors=True)

A = "11111111-aaaa-4aaa-8aaa-000000000001"
B = "11111111-aaaa-4aaa-8aaa-000000000002"
C = "11111111-aaaa-4aaa-8aaa-000000000003"
D = "11111111-aaaa-4aaa-8aaa-000000000004"
E = "11111111-aaaa-4aaa-8aaa-000000000005"
F = "11111111-aaaa-4aaa-8aaa-000000000006"
G = "11111111-aaaa-4aaa-8aaa-000000000007"
H = "11111111-aaaa-4aaa-8aaa-000000000008"
I = "11111111-aaaa-4aaa-8aaa-000000000009"

# --- Linux Stable: the .jsonl mutation log (VS Code >= 1.109) ---------------------------------
ws1 = f"{LINUX}/workspaceStorage/0a1b2c3d4e5f60718293a4b5c6d7e8f9"
write(f"{ws1}/workspace.json", j({"folder": "file:///home/dev/code/shop"}))
state_db(f"{ws1}/state.vscdb", [index([(A, "Flaky checkout test"), (F, "Stale index title")])])
a0 = session(A, 0, [req("r1", 1, "Why is the checkout test flaky?", [
    {"kind": "thinking", "value": ["Looking at ", "the test timing."]},
    {"value": "The test races the payment mock. "},
    {"kind": "inlineReference", "inlineReference": uri("/home/dev/code/shop/tests/checkout.rs")},
    {"value": " awaits nothing:\n\n```rust\nmock.await_ready().await;\n```\n\nAdd that line."},
])], repoData={"localBranch": "fix/flaky-checkout", "remoteUrl": "https://example.invalid/shop.git"})
lines = [
    {"kind": 0, "v": a0},
    {"kind": 2, "k": ["requests"], "v": [req("r2", 5, "Apply it and run the tests", [])]},
    {"kind": 2, "k": ["requests", 1, "response"], "v": [
        {"kind": "toolInvocationSerialized", "toolId": "copilot_readFile", "toolCallId": "c1",
         "invocationMessage": {"value": "Reading checkout.rs"}, "pastTenseMessage": "Read checkout.rs", "isComplete": True},
        {"kind": "textEditGroup", "uri": uri("/home/dev/code/shop/tests/checkout.rs"),
         "edits": [[{"range": {"startLineNumber": 4, "startColumn": 1, "endLineNumber": 4, "endColumn": 1},
                     "text": "    mock.await_ready().await;\n"}]], "done": True},
        {"kind": "toolInvocationSerialized", "toolId": "run_in_terminal", "toolCallId": "c2",
         "invocationMessage": "Running cargo test", "isComplete": True,
         "toolSpecificData": {"kind": "terminal", "commandLine": {"original": "cargo test checkout"},
                              "cwd": uri("/home/dev/code/shop"),
                              "terminalCommandOutput": {"text": "test checkout ... ok"},
                              "terminalCommandState": {"exitCode": 0}}},
        {"value": "All green now."},
    ]},
    # A third request that was cancelled and then truncated away by a Push with `i`.
    {"kind": 2, "k": ["requests"], "v": [req("r3", 7, "DROPPED cancelled request", [])]},
    {"kind": 2, "k": ["requests"], "v": [req("r3b", 8, "Thanks, commit it", [{"value": "Committed."}], model="copilot/claude-sonnet-5")], "i": 2},
    {"kind": 1, "k": ["customTitle"], "v": "Checkout flake fix"},
    {"kind": 3, "k": ["repoData", "remoteUrl"]},
]
write(f"{ws1}/chatSessions/{A}.jsonl", "\n".join(j(l) for l in lines) + "\n" + '{"kind":1,"k":["requests",2,"vo')
# Both generations of one session: the .jsonl wins and the .json is ignored.
f_new = session(F, 10, [req("r1", 11, "Rename the cart module", [{"value": "Renamed to basket."}])])
write(f"{ws1}/chatSessions/{F}.jsonl", j({"kind": 0, "v": f_new}) + "\n")
write(f"{ws1}/chatSessions/{F}.json", j(session(F, 10, [req("r1", 11, "STALE json copy", [])])))
# Unknown future version: skipped with a warning.
write(f"{ws1}/chatSessions/{G}.jsonl", j({"kind": 0, "v": session(G, 12, [req("r1", 12, "From the future", [])], version=9)}) + "\n")
# A bad middle line and an unknown mutation kind.
h_lines = [j({"kind": 0, "v": session(H, 13, [req("r1", 13, "Explain the basket totals", [{"value": "They sum line items."}])])}),
           "{not json", j({"kind": 7, "k": ["x"]}), j({"kind": 1, "k": ["customTitle"], "v": "Basket totals"})]
write(f"{ws1}/chatSessions/{H}.jsonl", "\n".join(h_lines) + "\n")
# An empty session (opened, nothing asked): not indexed.
write(f"{ws1}/chatSessions/{I}.jsonl", j({"kind": 0, "v": session(I, 14, [])}) + "\n")

# A remote (WSL) workspace: the transcript stays on the client, project is the remote path.
ws2 = f"{LINUX}/workspaceStorage/9f8e7d6c5b4a39281706f5e4d3c2b1a0"
write(f"{ws2}/workspace.json", j({"folder": "vscode-remote://wsl%2BUbuntu/home/dev/code/api"}))
write(f"{ws2}/chatSessions/{B}.jsonl", j({"kind": 0, "v": session(B, 20, [
    req("r1", 21, "Where are webhook retries configured?", [{"value": "In `config/webhooks.toml`."}])])}) + "\n")

# --- macOS Insiders: the legacy .json snapshot (VS Code < 1.109, version 2) ------------------
ws3 = f"{MAC}/workspaceStorage/5d41402abc4b2a76b9719d911017c592"
write(f"{ws3}/workspace.json", j({"workspace": "file:///Users/dev/code/monorepo/monorepo.code-workspace"}))
c = session(C, 30, [
    {"requestId": "r1", "timestamp": t(31), "message": "Old string message: list the packages",
     "response": [{"value": "There are three packages."}], "agent": {"id": "github.copilot.default"}},
], version=2, computedTitle="Monorepo packages")
write(f"{ws3}/chatSessions/{C}.json", json.dumps(c, indent=2))

# --- Windows Stable: empty-window and transferred sessions in globalStorage ------------------
state_db(f"{WIN}/globalStorage/state.vscdb", [index([(D, "Regex for semver")])])
d = session(D, 40, [req("r1", 41, "Write a regex for semver", [{"value": "```regex\n^\\d+\\.\\d+\\.\\d+$\n```"}])],
            workingDirectory=None)
write(f"{WIN}/globalStorage/emptyWindowChatSessions/{D}.jsonl", j({"kind": 0, "v": d}) + "\n")
e = session(E, 50, [req("r1", 51, "Continue the migration plan", [{"value": "Step two: backfill."}])],
            workingDirectory=uri("/c:/Users/dev/code/migrate"))
write(f"{WIN}/globalStorage/transferredChatSessions/{E}.json", j(e))
