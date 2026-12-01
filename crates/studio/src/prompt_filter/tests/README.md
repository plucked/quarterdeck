# Prompt filter scenarios

These tests drive complete prompt filter drafts with typed inputs: each
rejection code, all-or-nothing calls, reason replacement, unmarking, paging
the matches, and receipts bound to content and sealed by finishing. No agent,
transport or database is involved; the MCP adapter and run are tested beside
their own code and in the crate's `tests/`.
