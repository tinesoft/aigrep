import json, os, sys
root = sys.argv[1]
def w(path, lines, partial=None):
    p = os.path.join(root, path); os.makedirs(os.path.dirname(p), exist_ok=True)
    with open(p, 'w') as f:
        for l in lines: f.write(json.dumps(l, separators=(',', ':')) + '\n')
        if partial: f.write(partial)
def L(ts, typ, payload): return {"timestamp": ts, "type": typ, "payload": payload}
def msg(role, kind, text): return {"type": "message", "role": role, "content": [{"type": kind, "text": text}]}

A = "0193a1b2-c3d4-7e5f-8a9b-00000000000a"
B = "0193a1b2-c3d4-7e5f-8a9b-00000000000b"
C = "0193a1b2-c3d4-7e5f-8a9b-00000000000c"
D = "0193a1b2-c3d4-7e5f-8a9b-00000000000d"

def legacy(id, cwd, day):
    t = lambda m: f"2026-11-{day}T11:{m:02d}:00.000Z"
    return [
        L(t(5), "session_meta", {"id": id, "session_id": id, "timestamp": t(5), "cwd": cwd, "originator": "codex_cli_rs",
            "cli_version": "0.176.0", "source": "cli", "model_provider": "openai", "history_mode": "legacy",
            "base_instructions": {"text": "<redacted>"},
            "git": {"commit_hash": "abc123", "branch": "main", "repository_url": "https://example.invalid/billing.git"}}),
        L(t(5), "turn_context", {"turn_id": "t1", "cwd": cwd, "model": "gpt-5.5-codex"}),
        L(t(5), "response_item", msg("developer", "input_text", "<permissions instructions>sandbox</permissions instructions>")),
        L(t(5), "response_item", msg("user", "input_text", "<environment_context>\n  <cwd>" + cwd + "</cwd>\n</environment_context>")),
        L(t(5), "response_item", msg("user", "input_text", "# AGENTS.md instructions for " + cwd + "\n\nbe nice")),
        L(t(6), "response_item", msg("user", "input_text", "Why do invoice totals drift by a cent?")),
        L(t(6), "event_msg", {"type": "user_message", "message": "Why do invoice totals drift by a cent?"}),
        L(t(6), "response_item", {"type": "reasoning", "summary": [], "encrypted_content": None}),
        L(t(7), "response_item", {"type": "function_call", "name": "shell_command", "arguments": json.dumps({"command": "rg -n round src/"}), "call_id": "call_sh1"}),
        L(t(7), "response_item", {"type": "function_call_output", "call_id": "call_sh1", "output": "src/invoice.rs:12: total.round()"}),
        L(t(8), "response_item", {"type": "custom_tool_call", "name": "apply_patch", "call_id": "call_p1",
            "input": "*** Begin Patch\n*** Update File: src/invoice.rs\n@@\n-    total.round()\n+    total.round_dp(2)\n*** End Patch"}),
        L(t(8), "event_msg", {"type": "patch_apply_end", "call_id": "call_p1", "success": True,
            "changes": {cwd + "/src/invoice.rs": {"type": "update", "unified_diff": "@@ -12 +12 @@\n-    total.round()\n+    total.round_dp(2)", "move_path": None}}}),
        L(t(8), "response_item", {"type": "custom_tool_call_output", "call_id": "call_p1", "output": "Success. Updated the following files:\nM src/invoice.rs"}),
        L(t(9), "response_item", {"type": "function_call", "name": "mcp__linear__search", "arguments": json.dumps({"query": "rounding"}), "call_id": "call_m1"}),
        L(t(9), "response_item", {"type": "function_call_output", "call_id": "call_m1", "output": "BILL-42 rounding drift"}),
        L(t(10), "response_item", msg("assistant", "output_text", "Totals were rounded per line. Round once:\n\n```rust\nlet total = lines.sum().round_dp(2);\n```\n\nThat fixes the drift.")),
        L(t(10), "event_msg", {"type": "agent_message", "message": "Totals were rounded per line."}),
        L(t(11), "response_item", msg("user", "input_text", "<user_shell_command>\n<command>cargo test</command>\n<result>\nok. 12 passed\n</result>\n</user_shell_command>")),
        L(t(11), "event_msg", {"type": "token_count", "info": None}),
    ]

w(f"sessions/2026/11/29/rollout-2026-11-29T11-05-00-{A}.jsonl", legacy(A, "/tmp/aigrep-fixture/billing-api", "29"),
  partial='{"timestamp":"2026-11-29T11:12:00.000Z","type":"response_item","payload":{"type":"mess')

pt = lambda m: f"2026-12-01T09:{m:02d}:00.000Z"
cwdb = "/tmp/aigrep-fixture/billing-api"
w(f"sessions/2026/12/01/rollout-2026-12-01T09-00-00-{B}.jsonl", [
    L(pt(0), "session_meta", {"id": B, "session_id": B, "timestamp": pt(0), "cwd": cwdb, "cli_version": "0.176.0",
        "source": "cli", "model_provider": "openai", "history_mode": "paginated", "forked_from_id": A,
        "git": {"branch": "fix/rounding"}}),
    L(pt(0), "turn_context", {"turn_id": "t1", "cwd": cwdb, "model": "gpt-5.5"}),
    L(pt(0), "event_msg", {"type": "turn_started", "turn_id": "t1"}),
    L(pt(1), "response_item", msg("user", "input_text", "Add a regression test for the cent drift")),
    L(pt(1), "event_msg", {"type": "item_completed", "item": {"type": "UserMessage", "id": "u1", "content": [{"type": "text", "text": "Add a regression test for the cent drift"}]}}),
    L(pt(2), "response_item", {"type": "function_call", "name": "exec_command", "arguments": json.dumps({"cmd": "cargo test invoice"}), "call_id": "call_x1"}),
    L(pt(2), "event_msg", {"type": "item_completed", "item": {"type": "CommandExecution", "id": "call_x1", "command": ["bash", "-lc", "cargo test invoice"],
        "cwd": cwdb, "aggregated_output": "test invoice::drift ... ok", "exit_code": 0}}),
    L(pt(3), "event_msg", {"type": "item_completed", "item": {"type": "FileChange", "id": "fc1",
        "changes": {cwdb + "/tests/drift.rs": {"type": "add", "content": "#[test]\nfn drift() {}"}}}}),
    L(pt(4), "response_item", msg("assistant", "output_text", "Added tests/drift.rs; it passes.")),
    L(pt(4), "event_msg", {"type": "item_completed", "item": {"type": "AgentMessage", "id": "a1", "content": [{"type": "Text", "text": "Added tests/drift.rs; it passes."}]}}),
    L(pt(5), "turn_context", {"turn_id": "t2", "cwd": cwdb, "model": "gpt-5.5"}),
    L(pt(5), "response_item", {"type": "local_shell_call", "call_id": "call_l1", "status": "completed", "action": {"type": "exec", "command": ["git", "status"]}}),
    L(pt(5), "response_item", {"type": "function_call_output", "call_id": "call_l1", "output": "nothing to commit"}),
    L(pt(6), "event_msg", {"type": "turn_complete", "turn_id": "t2"}),
])

w(f"archived_sessions/rollout-2026-11-20T08-00-00-{C}.jsonl", legacy(C, "/tmp/aigrep-fixture/gone-project", "20"))

ut = lambda m: f"2026-12-02T10:{m:02d}:00.000Z"
w(f"sessions/2026/12/02/rollout-2026-12-02T10-00-00-{D}.jsonl", [
    L(ut(0), "session_meta", {"id": D, "session_id": B, "timestamp": ut(0), "cwd": cwdb, "cli_version": "0.190.0",
        "source": {"subagent": "review"}, "history_mode": "future", "parent_thread_id": B}),
    L(ut(0), "holographic_state", {"anything": 1}),
    L(ut(1), "response_item", msg("user", "input_text", "Review the drift fix")),
    "not json at all",
    L(ut(2), "response_item", msg("assistant", "output_text", "Looks right.")),
])
with open(os.path.join(root, "session_index.jsonl"), "w") as f:
    f.write(json.dumps({"id": A, "thread_name": "cent drift", "updated_at": "2026-11-29T11:20:00Z"}) + "\n")
    f.write(json.dumps({"id": A, "thread_name": "invoice cent drift", "updated_at": "2026-11-29T11:30:00Z"}) + "\n")
