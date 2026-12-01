# Prompt filter drafts

This module owns a synchronous, in-memory draft over the candidate paths of
one prompt filter run. The agent marks the files whose change satisfies the
reviewer's instruction, each with a short reason, may change or remove marks,
and finishes. A mark or unmark call is checked whole: an unknown or repeated
path, an empty or overlong reason, an empty or oversized batch, or a finished
filter rejects the call with typed issues and changes nothing.

Finishing seals the matches (none is a valid result) and returns a receipt
bound to the run, snapshot, contract, every candidate path and the matches
with their reasons in inventory order; the finished matches are handed out
only for that exact receipt.

It does not read or page diffs (the run writes them to files the agent reads
with its own tools), decode MCP arguments, start processes or save results:
the MCP adapter, the run and the app do that around it.
