# ADR-6: Where Tailwind runs

- **Status:** Accepted
- **Date:** 2026-09-05
- **Task:** NB-030

## Context

Folder styling (§8 of the plan) lets a `_note.tailwind.css` in any folder style
the notes beneath it. Tailwind v4 generates utilities on demand from the class
names a document uses, so something has to run Tailwind's compiler whenever a
note's classes or its folder's stylesheets change.

Three options were on the table:

1. **A Web Worker in the application webview**, using the `tailwindcss` package's
   programmatic API.
2. **A sidecar binary**: ship the standalone `tailwindcss` executable and shell
   out to it with `--input`/`--content` against a temporary directory.
3. **A Rust reimplementation.** Never seriously considered; Tailwind's semantics
   are defined by its implementation.

The plan called for option 1 with option 2 as the fallback, and asked for the
decision to be validated rather than assumed.

## What was verified

Against `tailwindcss@4.3.3`:

- The programmatic API is `compile(css, { base, loadStylesheet, loadModule })`,
  returning `build(candidates) => string`. That is exactly the shape the design
  needs: strings in, string out.
- `apps/desktop/e2e/tailwind/build-worker.mjs` bundles the worker for the
  browser with **no external dependencies and no Node builtins**. A build that
  needed `fs` or `path` would fail here.
- `apps/desktop/e2e/tailwind/compile.spec.ts` runs that bundle in a real browser
  `Worker` under Playwright and compiles `@import "tailwindcss"` against a
  candidate list. It asserts the requested utilities are present and that
  unrequested ones are not.

Two refusals are verified in the same suite, because they are the reason the
worker is safe to run at all:

- `@plugin` and `@config` fail: `loadModule` rejects. Those directives load
  JavaScript, and a stylesheet inside a vault must never execute JavaScript in
  the application's context. `nb_core::styles::diagnostics` reports the same
  thing to the user with an explanation rather than a stack trace.
- An `@import` the worker cannot satisfy fails rather than resolving to
  something else. In the application, imports are answered by
  `style_read_import`, which validates the path through `VaultPath`, so a
  stylesheet cannot import its way out of the vault.

Measured compile time in the browser harness: under 150 ms for a small entry
with three candidates, including worker startup. Not a benchmark of large
vaults, and not measured on Windows or Linux.

## Decision

**Option 1: the worker.** The sidecar is not shipped.

The worker never sees a path and never touches a file. It receives the entry
stylesheet's text and the class names the Rust renderer found in the note, and
returns CSS, which the host caches under the cascade hash and serves from the
preview origin. Everything privileged — reading the entry, resolving imports,
deciding what counts as a candidate — stays in Rust.

## Consequences

- No extra binary to bundle, sign, or keep in step with the app's Tailwind
  version, and no temporary directory holding vault content.
- Compilation costs main-process memory rather than a subprocess, and is only
  paid by vaults that actually contain a `_note.tailwind.css`; the worker is
  started lazily.
- A future Tailwind release that requires filesystem access would break this
  approach. The Playwright check above is what turns that into a failing test
  rather than a broken preview, and option 2 remains available.
- `@plugin`/`@config` support is deliberately absent. This is a capability gap
  against upstream Tailwind, documented in `docs/vault-format.md`, and it is not
  negotiable: the alternative is running vault-authored JavaScript inside
  NoteBrowse.
