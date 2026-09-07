# ADR-12: The IPC contract is generated from Rust

- **Status:** Accepted
- **Date:** 2026-09-07
- **Task:** NB-005

## Context

Every command payload crossing the Tauri boundary exists twice: as a Rust type
and as a TypeScript type. Hand-maintaining both is a standing source of bugs
that typecheck on each side and fail at runtime.

## Decision

Rust is the source of truth. `scripts/gen-types.sh` runs `cargo test` with a
`ts` feature, lets ts-rs emit one file per type into
`packages/shared-types/src/generated`, builds a barrel, and formats the output.
The result is checked in.

## Consequences

Checking the output in means the frontend typechecks, lints, and tests without a
Rust toolchain — which keeps the frontend CI job fast and lets someone work on
the UI without installing Rust.

It also means the generated files can drift from the Rust types if someone
forgets to regenerate. The mitigation is that regenerating is one command and
the diff is obvious in review.

Two traps, both hit during implementation and both now documented in
`docs/development.md`:

- **ts-rs only emits a type that carries `#[ts(export)]`.** A `#[derive(TS)]`
  without it produces nothing, and no error — the first run of the generator
  emitted zero files.
- **`i64` and `u64` map to `bigint`.** That is correct for Rust and wrong for
  anything crossing JSON, where they are numbers. Every such field is annotated
  `ts(type = "number")`.

The generator also runs Prettier over its output. Without that, every
regeneration failed the `prettier --check` gate, which trained everyone to
ignore a failing gate — the worst possible outcome for a quality check.
