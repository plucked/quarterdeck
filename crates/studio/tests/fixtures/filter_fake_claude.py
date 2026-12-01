#!/usr/bin/env python3
"""Offline fake CLI for the prompt filter: drives the real per-run MCP endpoint
and records what it was given next to this script (its cwd is the run's folder)."""
import json
import os
from pathlib import Path
import sys
import time
import urllib.request

home = Path(sys.argv[0]).resolve().parent
arguments = sys.argv[1:]
(home / "arguments.json").write_text(json.dumps(arguments))
(home / "prompt.txt").write_text(sys.stdin.read())
cwd = Path.cwd()
(home / "cwd.txt").write_text(str(cwd))
found = {}
for path in sorted(cwd.rglob("*")):
    if path.is_file():
        found[str(path.relative_to(cwd))] = path.read_text()
(home / "files.json").write_text(json.dumps(found))
(home / "endpoint.txt").write_text(os.environ["QUARTERDECK_MCP_URL"])
mode = (home / "mode.txt").read_text().strip()


def emit(event):
    print(json.dumps(event), flush=True)


emit({"type": "system", "subtype": "init", "model": "offline-sonnet"})
if mode == "cancel":
    time.sleep(30)
    sys.exit(1)

sequence = 0


def call(name, arguments):
    global sequence
    sequence += 1
    body = json.dumps({"jsonrpc": "2.0", "id": sequence, "method": "tools/call", "params": {"name": name, "arguments": arguments, "_meta": {"io.modelcontextprotocol/protocolVersion": "2026-07-28", "io.modelcontextprotocol/clientInfo": {"name": "offline-filter-test", "version": "1"}, "io.modelcontextprotocol/clientCapabilities": {}}}}).encode()
    request = urllib.request.Request(os.environ["QUARTERDECK_MCP_URL"], data=body, headers={
        "Content-Type": "application/json", "Accept": "application/json, text/event-stream",
        "Authorization": "Bearer " + os.environ["QUARTERDECK_MCP_TOKEN"],
        "MCP-Protocol-Version": "2026-07-28", "Mcp-Method": "tools/call", "Mcp-Name": name,
    })
    with urllib.request.urlopen(request, timeout=5) as response:
        envelope = json.load(response)
    assert "error" not in envelope, envelope
    result = envelope["result"]
    emit({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": str(sequence), "is_error": result.get("isError", False), "content": result["content"]}]}})
    return result["structuredContent"]


inventory = call("filter_inventory", {})
assert "README.md" in inventory["paths"], inventory
if mode == "no_finish":
    receipt = "prompt-filter-v1:invented"
else:
    rejected = call("filter_mark", {"matches": [
        {"path": "src/nope.rs", "reason": "Does not exist."},
        {"path": "README.md", "reason": "Only fixes typos."},
    ]})
    assert rejected["status"] == "rejected", rejected
    assert rejected["issues"][0]["code"] == "unknown_path", rejected
    accepted = call("filter_mark", {"matches": [
        {"path": "README.md", "reason": "Only fixes typos."},
        {"path": "src/lib.rs", "reason": "Renames a local."},
    ]})
    assert accepted["matched"] == 2, accepted
    call("filter_unmark", {"paths": ["src/lib.rs"]})
    matches = call("filter_read_matches", {})
    assert [found["path"] for found in matches["matches"]] == ["README.md"], matches
    finished = call("filter_finish", {})
    receipt = finished["validation_receipt"]
    if mode == "wrong_receipt":
        receipt = receipt[:-1] + ("0" if receipt[-1] != "0" else "1")

emit({"type": "result", "subtype": "success", "is_error": False,
      "structured_output": {"validation_receipt": receipt}, "total_cost_usd": 0.0, "session_id": "offline-session"})
if mode == "failed_exit":
    sys.exit(7)
