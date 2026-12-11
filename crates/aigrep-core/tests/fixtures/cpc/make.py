import json, os, sys
home = sys.argv[1]
def w(path, lines, partial=None, raw=None):
    p = os.path.join(home, path); os.makedirs(os.path.dirname(p), exist_ok=True)
    with open(p, 'w') as f:
        for l in lines: f.write(json.dumps(l, separators=(',', ':')) + '\n')
        if raw: f.write(raw)
        if partial: f.write(partial)
def text(path, body):
    p = os.path.join(home, path); os.makedirs(os.path.dirname(p), exist_ok=True)
    with open(p, 'w') as f: f.write(body)

n = 0
def E(ts, typ, data, **extra):
    global n; n += 1
    e = {"id": f"00000000-0000-4000-8000-{n:012d}", "timestamp": ts, "parentId": None, "type": typ, "data": data}
    e.update(extra); return e
def start(sid, ts, cwd, branch, version=1, model="claude-sonnet-4.6"):
    ctx = {"cwd": cwd, "gitRoot": cwd, "repository": "acme/shop", "hostType": "github"}
    if branch: ctx["branch"] = branch
    return E(ts, "session.start", {"sessionId": sid, "version": version, "producer": "copilot-agent",
        "copilotVersion": "1.0.124", "startTime": ts, "selectedModel": model, "context": ctx})
def ws(sid, cwd, branch, name, created, updated):
    lines = [f"id: {sid}", f"cwd: {cwd}", f"git_root: {cwd}", "repository: acme/shop", "host_type: github"]
    if branch: lines.append(f"branch: {branch}")
    if name: lines.append(f"name: {name}")
    lines += ["user_named: false", "summary_count: 0", f"created_at: {created}", f"updated_at: {updated}",
        "future_field:", "  nested: ignored"]
    return "\n".join(lines) + "\n"

S = ".copilot/session-state/"
A = "c0a1b2c3-0000-4000-8000-00000000000a"
B = "c0a1b2c3-0000-4000-8000-00000000000b"
C = "c0a1b2c3-0000-4000-8000-00000000000c"
D = "c0a1b2c3-0000-4000-8000-00000000000d"
t = lambda day, m: f"2026-12-{day:02d}T10:{m:02d}:00.000Z"

# A: basic session; skips hidden skill injections, ephemeral deltas and checkpoint replays.
a = [
    start(A, t(1, 0), "/tmp/shop", "main"),
    E(t(1, 1), "user.message", {"content": "Why do the flaky webhook retries pile up?", "transformedContent": "<x>scrubbed</x>"}),
    E(t(1, 1), "user.message", {"content": "skill body injected", "source": "skill-pdf"}),
    E(t(1, 2), "assistant.message_delta", {"messageId": "m1", "deltaContent": "Retr"}, ephemeral=True),
    E(t(1, 2), "assistant.message", {"messageId": "m1", "content": "Retries run without jitter:\n\n```ts\nawait sleep(backoff(attempt));\n```\n\nAdd jitter.", "model": "claude-sonnet-4.6"}),
    E(t(1, 2), "user.message", {"content": "Why do the flaky webhook retries pile up?"}, checkpoint=True),
    E(t(1, 3), "session.shutdown", {"shutdownType": "routine", "currentModel": "claude-sonnet-4.6"}),
]
w(S + A + "/events.jsonl", a)
text(S + A + "/workspace.yaml", ws(A, "/tmp/shop", "main", "'Webhook retries'", t(1, 0), t(1, 3)))
text(S + A + "/plan.md", "# plan\n")

# B: tools, shell, edit, model change, a chunked answer, a bad line and a partial last line.
b = [
    start(B, t(2, 0), "/tmp/shop", "feat/tax"),
    E(t(2, 1), "user.message", {"content": "Run the tax tests and fix the rounding"}),
    E(t(2, 2), "tool.execution_start", {"toolCallId": "tc1", "toolName": "bash",
        "arguments": {"command": "cd /tmp/shop && npm test -- tax", "description": "run tests"},
        "shellToolInfo": {"possiblePaths": [], "hasWriteFileRedirection": False, "displayCommand": "npm test -- tax"}}),
    E(t(2, 3), "tool.execution_complete", {"toolCallId": "tc1", "success": False,
        "result": {"content": "1 failing: rounds 0.005 down", "detailedContent": "FAIL tax.test.ts\n1 failing: rounds 0.005 down"},
        "shellExecution": {"exitCode": 1}}),
    E(t(2, 4), "session.model_change", {"previousModel": "claude-sonnet-4.6", "newModel": "gpt-5.5"}),
    E(t(2, 5), "tool.execution_start", {"toolCallId": "tc2", "toolName": "edit",
        "arguments": {"path": "/tmp/shop/src/tax.ts", "old_str": "Math.floor", "new_str": "Math.round"}}),
    E(t(2, 5), "tool.execution_complete", {"toolCallId": "tc2", "success": True,
        "result": {"content": "File edited", "detailedContent": "--- a/src/tax.ts\n+++ b/src/tax.ts\n@@ -3 +3 @@\n-  return Math.floor(x)\n+  return Math.round(x)"},
        "fileEdits": [{"path": "/tmp/shop/src/tax.ts", "kind": "edit"}]}),
    E(t(2, 6), "tool.execution_start", {"toolCallId": "tc3", "toolName": "view", "arguments": {"path": "/tmp/shop/README.md"}}),
    E(t(2, 6), "tool.execution_complete", {"toolCallId": "tc3", "success": False, "error": {"message": "no such file README.md"}}),
    E(t(2, 7), "assistant.message", {"messageId": "m2", "content": "Rounding now uses ", "model": "gpt-5.5", "apiCallId": "call-9", "chunkIndex": 0, "chunkCount": 2}),
    E(t(2, 7), "assistant.message", {"messageId": "m3", "content": "half-up, tests pass.", "model": "gpt-5.5", "apiCallId": "call-9", "chunkIndex": 1, "chunkCount": 2}),
    E(t(2, 8), "session.title_changed", {"title": "Tax rounding"}),
    E(t(2, 9), "session.context_changed", {"cwd": "/tmp/shop/api", "branch": "feat/tax-2"}),
]
w(S + B + "/events.jsonl", b, raw="{not json\n", partial='{"id":"x","timestamp":"2026-12-02T10:10:00.000Z","type":"user.mes')
text(S + B + "/workspace.yaml", f"id: {B}\ncreated_at: {t(2, 0)}\nupdated_at: {t(2, 9)}\n")

# C: orphan project, unknown event format version, subagent events kept.
c = [
    start(C, t(3, 0), "/nonexistent/old", None, version=9),
    E(t(3, 1), "user.message", {"content": "Summarise the legacy importer"}),
    E(t(3, 2), "assistant.message", {"messageId": "m4", "content": "The importer reads CSV in batches."}, agentId="explore-1"),
]
w(S + C + "/events.jsonl", c)
text(S + C + "/workspace.yaml", ws(C, "\"/nonexistent/old\"", None, None, t(3, 0), t(3, 2)))

# A legacy flat transcript, no longer supported by Copilot CLI itself.
w(S + "c0a1b2c3-0000-4000-8000-0000000000ff.jsonl", [{"type": "user", "content": "old"}])

# D: a store that older CLIs wrote under XDG_STATE_HOME and that was never migrated.
d = [start(D, t(4, 0), "/tmp/old-repo", "main"), E(t(4, 1), "user.message", {"content": "Migrate the cron jobs to systemd timers"})]
w(".local/state/.copilot/session-state/" + D + "/events.jsonl", d)
