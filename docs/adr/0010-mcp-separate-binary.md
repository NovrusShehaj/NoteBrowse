# ADR-10: The MCP server is a separate binary sharing nb-core

- **Status:** Accepted
- **Date:** 2026-09-07
- **Task:** NB-060

## Context

`notebrowse-mcp` exposes a vault to any MCP client. That client is not the
application: it did not open the vault, the user may not be watching it, and its
model is subject to the same injection pressure as the built-in assistant — with
no review UI in front of a write.

Where should the decision to allow writes live?

## Decision

Two gates, and both must open.

1. **The launch mode.** `--mode read-only` is the default. Write access requires
   the user to edit their MCP client's configuration, which is a file outside
   the vault.
2. **The vault policy file.** `<vault>/.notebrowse/mcp-policy.json` may narrow
   further, with a write allowlist and a deny list.

The asymmetry is the point: the policy file can only ever **narrow**. A vault
containing `{"mode": "write"}` gains nothing.

## Consequences

A downloaded vault cannot arrange to be writable, because the mode is not read
from inside it. This is the same principle as trust levels for the preview:
capability lives outside the content it governs.

`.notebrowse/` is never writable over MCP in any mode, because a tool that could
rewrite the policy file could rewrite its own permissions.

Denied folders are **omitted** from listings and resources rather than merely
refused on read. The existence of a folder's contents is itself something a deny
list is written to withhold.

The write tools are still _listed_ in read-only mode, with the reason in their
description and a tool error explaining how to enable them. A client should be
able to tell "not permitted here" from "this build is too old to have it", and a
tool that silently vanishes reads as the latter.

`propose_*` tools are deliberately **not** exposed over MCP. They build a change
set for the user to review in the application, and an external client has no
review UI to show it in — offering a proposal nothing could ever apply would be
a dead end. External clients write directly under `--mode write`, or not at all.
