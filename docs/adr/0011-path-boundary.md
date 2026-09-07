# ADR-11: One gate for every path

- **Status:** Accepted
- **Date:** 2026-09-07
- **Task:** NB-010

## Context

Paths reach the filesystem from the UI, from links inside notes, from agent tool
calls, from MCP requests, and from resource URIs. Each is untrusted, and the
ways a path can escape a directory are numerous and platform-specific: `..` in
several encodings, absolute paths, drive letters, UNC prefixes, NUL bytes,
Windows reserved names, trailing dots and spaces, and symlinks.

The usual approach is to validate at each entry point. The usual outcome is that
one entry point is missed.

## Decision

A single type, `VaultPath`, constructed only by `VaultRoot::resolve`. It is the
only way a path enters privileged code. Nothing else joins user input onto a
path anywhere in the codebase.

`VaultPath` carries both forms: the vault-relative POSIX string, which crosses
IPC, goes into the index, and appears in URLs; and the canonical absolute path,
which never leaves the host.

## Consequences

The validation lives in one place, so the tests for it cover every caller. That
is the whole argument: a proptest generating hostile paths tests the MCP server,
the agent, the protocol handler, and the UI at once.

It also means the invariant is checkable by reading. "Does `Path::join` appear
on user input anywhere?" is a grep, and the answer has to be no.

Callers pay a small cost: they hold a `VaultPath` rather than a `&str`, and
functions that used to take a path now take a resolved one. In exchange, a
function that has a `VaultPath` knows it is inside the vault, and does not need
to check again.

Layers above may add their own rules — the MCP server's deny list, the agent's
protected-path prompts — but those **narrow**. None of them can widen what the
gate allows, and none of them is the gate.
