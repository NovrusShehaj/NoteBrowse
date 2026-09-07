# ADR-2: The render pipeline lives in Rust, served over a custom scheme

- **Status:** Accepted
- **Date:** 2026-09-04
- **Task:** NB-021, NB-022

## Context

Markdown and HTML have to become sanitized, styled documents. That can happen in
TypeScript (marked or markdown-it, plus DOMPurify, into a `srcdoc` iframe) or in
Rust (comrak, ammonia, lol_html, served over a custom protocol).

## Decision

Rust: comrak for Markdown, ammonia for sanitization, syntect for highlighting,
lol_html for streaming HTML rewriting. The result is served on the `nbpreview`
scheme rather than injected as a string.

## Why

**One pipeline, three consumers.** The preview, the MCP server's
`render_preview_html`, and the HTML export all need the same sanitized output.
In TypeScript, the MCP server — a separate Rust binary — would need a second
implementation, and two sanitizers is one more than the number that can be
trusted.

**Sanitization happens before the webview.** Content is sanitized in the
privileged process, so what crosses the boundary is already safe. A pipeline in
the webview would sanitize content that had already arrived.

**Real URLs.** Serving over a scheme means relative image paths, relative links,
and anchor navigation work the way they do on the web, with no rewriting. A
`srcdoc` document has no URL, so every relative reference must be resolved and
substituted in advance — which means parsing and rewriting every attribute, and
getting that exactly right for every element that can carry a URL.

## Consequences

Rendering is not instantaneous and happens off the UI thread, in a thread spawned
per request. A slow note must not freeze the application.

The preview shows what is on **disk**, not what is in the editor, unless the app
tells it otherwise. `vault_set_draft` hands the host the buffer being typed, and
the protocol handler prefers it. Without that, split view would lag by a save.

Anything derived from the document — the outline, the classes a note uses for
Tailwind, the links for the index — is extracted in Rust during the same parse
rather than re-derived in TypeScript from the rendered HTML.

Raw HTML embedded in Markdown is parsed and sanitized rather than passed
through. Comrak is configured with `render.unsafe = true` deliberately: dropping
raw HTML at parse time would mangle legitimate markup like `<details>`, and
would tempt a caller into thinking sanitization had already happened.
