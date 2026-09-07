# ADR-8: Agent core in TypeScript; network, secrets, and policy in Rust

- **Status:** Accepted
- **Date:** 2026-09-07
- **Task:** NB-051

## Context

The assistant talks to model providers, which means a credential and an outbound
HTTPS request. The obvious implementation — `fetch` from the webview with the
key in a header — puts the key in the part of the application that hostile
content is closest to, and opens `connect-src` to the internet.

## Decision

Keys live in the operating system keychain. The webview never holds one.

An adapter builds a request with a `{{secret:<providerId>}}` placeholder where
the credential belongs. A Rust gateway substitutes it at the moment of sending
and streams the response back over a Tauri Channel. The application's CSP keeps
`connect-src` closed to the internet, so the gateway is the only route out.

A provider is a **pinned destination**: the host is fixed when the provider is
configured, and nothing at request time can widen it.

## Consequences

There is no command that returns a key. `secrets_has` answers a boolean;
`secrets_set` and `secrets_delete` are write-only. That is a deliberate absence
— it means there is nothing to leak into component state, a screenshot, a crash
report, a log line, or a session file, because the value never exists there.

The gateway enforces, in order: the provider is configured; the method is POST;
the URL is https; the URL's host **equals** the pinned host; the body is within
size; the body contains no placeholder; every header is on a fixed allowlist and
contains no line break; and any placeholder names this provider and not another.
Only then is the keychain read.

Two details that are easy to get wrong and are tested:

- **Host parsing must take the part after the last `@`.** Otherwise
  `https://api.anthropic.com@evil.example.com/` reads as the pinned host to a
  naive parser and as `evil.example.com` to the HTTP client.
- **Redirects are refused outright.** Following a 302 is the standard way an
  `Authorization` header ends up on a host that was never pinned.

The cost is that an adapter cannot use a provider's official SDK, since those
expect to make the request themselves. Adapters are therefore pure translation:
request in, gateway request out; bytes in, normalized events out. That turns out
to be a benefit for testing — an adapter is exercised with captured wire bytes
and no network at all.
