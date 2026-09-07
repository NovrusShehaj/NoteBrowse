# ADR-3: Sandboxed iframe on a separate origin for the preview

- **Status:** Accepted
- **Date:** 2026-09-07
- **Task:** NB-020, NB-024

## Context

NoteBrowse renders Markdown and HTML that the user may not have written — a
vault can be cloned, downloaded, or synced from somewhere else. That content has
to look like a web page, because that is the product, while having no reach into
the application.

Three isolation strategies were available:

1. **Sanitize and render inline** in the application's DOM.
2. **A `srcdoc` iframe**, sandboxed.
3. **A separate origin**, served by a custom protocol handler, in an iframe
   sandboxed without `allow-same-origin`.

## Decision

Option 3. Note content is served on the `nbpreview` scheme and framed with a
sandbox that deliberately omits `allow-same-origin`.

## Why not the others

**Inline rendering** puts hostile content one sanitizer bug away from the
application's DOM, its state, and its IPC. Sanitizers are good and are still
regularly bypassed; a mistake there should not be a total compromise. It also
makes folder styling impossible to contain — CSS in the same document can select
the application's own chrome.

**`srcdoc`** inherits the parent's origin. It is sandboxed, but the isolation
depends entirely on the sandbox attribute being right, and a document that
reaches `window.parent` is reaching the application. A separate origin means the
browser enforces the boundary structurally.

## Consequences

The frame's origin is **opaque**, which has consequences that were not obvious
until they were tested:

- `'self'` in the CSP matches nothing. The policy has to name the explicit
  preview origin, or the app's own shim is blocked along with everything else.
- `frame-ancestors` has to name the **application** origin. `'none'` or `'self'`
  stops the app from framing the preview at all.
- The frame cannot use `localStorage`, cookies, or anything origin-keyed. It
  does not need to.

Everything the preview needs from the app arrives through `postMessage`, and the
app checks `event.source` against its own frame and validates each message
against a schema before acting on it. The frame has no Tauri IPC at all.

Three real bugs were found by the NB-024 browser suite rather than by review:
the `'self'` mismatch, the `frame-ancestors` mistake, and permissions-policy
written in header syntax (`camera=()`) where attribute syntax (`camera 'none'`)
was required. The last one silently dropped the entire attribute.

The suite includes a **positive control** — a beacon that must fire in Scripts
mode. Without it, "everything was blocked" is indistinguishable from "the
fixture never loaded."
