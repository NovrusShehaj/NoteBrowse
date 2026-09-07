# ADR-4: Trust decisions are stored outside the vault

- **Status:** Accepted
- **Date:** 2026-09-05
- **Task:** NB-023

## Context

A note can be raised to a trust level where its scripts run. That grant has to
be recorded somewhere. The obvious place is `.notebrowse/trust.json`, next to
the other per-vault settings — it travels with the vault, survives a move, and
syncs with the folder.

Every one of those properties is a vulnerability.

## Decision

Trust grants live in the application data directory, keyed by vault id. Nothing
inside a vault is read to determine trust.

## Why

Vaults are portable by design: cloned from a repository, downloaded as a zip,
synced from a shared drive. If trust travelled with the vault, then a vault
someone else prepared could arrive with its own notes pre-approved to run
scripts, and the first render would execute them.

That is the whole argument, and it is the same argument as the MCP launch mode:
**capability must live outside the content it governs.**

## Consequences

**Trust does not travel between machines.** Open the same vault on a second
computer and everything is Static again. That is mildly annoying and exactly
right — the second machine has not made that decision.

**Trust does not survive forgetting a vault.** Removing it from the recent list
drops its grants.

**A vault cannot be shipped pre-trusted,** which is the property being bought.

The status bar shows the current level, and revoking is one action, per note,
per folder, or all at once.
