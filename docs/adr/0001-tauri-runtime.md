# ADR-1: Tauri 2 as the desktop runtime

- **Status:** Accepted
- **Date:** 2026-09-04
- **Task:** NB-001

## Context

NoteBrowse needs a desktop shell that can render arbitrary HTML and CSS — that
is the product — while keeping the filesystem, the network, and secrets out of
reach of the content it renders.

The candidates were Electron, Tauri 2, and a native UI toolkit per platform.

## Decision

Tauri 2, with `withGlobalTauri: false`, `freezePrototype: true`, and a capability
manifest that grants `core:default` plus three window permissions and nothing
else.

## Why not the others

**Electron** ships Chromium, which means one engine everywhere and a very
comfortable development experience. It also means the renderer is a Node
environment by default, and the security posture is a list of things to turn
off: `nodeIntegration`, `contextIsolation`, remote module, and so on. Tauri's
posture is the opposite — the webview has nothing until a capability is granted
— and for an application whose core feature is rendering untrusted documents,
default-deny is the right default. Bundle size (tens of MB rather than hundreds)
was a secondary benefit, not the reason.

**Native per platform** would mean three implementations of a Markdown and HTML
preview, which is the largest and most security-sensitive part of the product.

## Consequences

**Three webview engines.** WKWebView on macOS, WebView2 on Windows, WebKitGTK on
Linux. They differ, and preview isolation is exactly where they differ in ways
that matter. The security suite runs on Linux in CI for that reason, and the
Rust test suite runs on all three because path semantics differ too.

**Rust is required** to work on anything privileged. That is a real cost for
contributors and the reason `packages/shared-types` is checked in — the frontend
typechecks, lints, and tests without a Rust toolchain.

**The capability manifest is the audit surface.** No filesystem, shell, HTTP, or
dialog plugin is exposed to JavaScript, so the reach of the webview is exactly
the command list in `lib.rs`. That property is worth more than any individual
control, because it is checkable by reading one file.
