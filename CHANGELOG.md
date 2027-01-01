# Changelog

All notable changes to NoteBrowse are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[semantic versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.0] - 2026-12-31

First tagged release. Installers are unsigned: verify them against `SHA256SUMS`
on the GitHub Release, and see the README for opening the macOS and Windows
builds.

### Added

- **Vaults as plain folders.** Markdown and HTML notes, front matter that is
  preserved rather than rewritten, gitignore-style ignore rules, and a file
  watcher that reloads clean buffers and raises conflicts on dirty ones.
- **Sandboxed preview.** Notes render on a separate origin in an iframe without
  `allow-same-origin`, under a per-trust-level CSP with a per-response nonce.
  Three trust levels — Static, Scripts, Network — granted outside the vault.
  Browser-style chrome over it: back and forward across links followed inside
  the preview, a console that reports what the CSP blocked, a heartbeat
  watchdog that notices a wedged script, and a Stop control that ends one by
  taking the frame away.
- **Folder styling.** `_note.css` and `_note.tailwind.css` cascade root-first
  over the notes beneath them, compiled in a Web Worker, loaded only into the
  preview.
- **Search and links.** SQLite FTS5 with BM25 ranking and snippets, fuzzy quick
  open, wikilinks and relative links, backlinks, unresolved-link detection, and
  link rewriting on rename. `[[` completes against the index while you type,
  and a link that points at nothing offers to create the note it was reaching
  for.
- **Editor.** CodeMirror 6 with source, preview, and split views; tabs; drafts;
  autosave; conflict detection against the version loaded.
- **AI assistant.** Anthropic and OpenAI-compatible providers, streamed through
  a Rust gateway that pins each provider to its configured host, refuses
  redirects, and substitutes keys from the OS keychain. Four permission modes,
  session-scoped grants, and change sets applied atomically with snapshots and
  undo.
- **MCP server.** `notebrowse-mcp` exposes twelve vault tools, resources, and
  prompts over stdio. Read-only by default; a vault-side policy file can narrow
  further but never widen.
- **Export.** A note as a single self-contained HTML file with its folder styles
  inlined and no script of any kind.
- **Accessibility.** Keyboard navigation throughout, a rebindable command
  registry with conflict detection, three themes including high contrast, and an
  axe suite over the real application DOM.

### Changed

- Ubuntu CI and release jobs can run on a self-hosted Ubuntu runner selected by
  the `CI_RUNS_ON` repository variable, with fork pull requests kept on
  GitHub-hosted runners and a Linux-only matrix by default while hosted billing
  is unavailable. Linux system dependency steps check for preinstalled packages
  instead of invoking `sudo` on self-hosted runners. See
  [`docs/self-hosted-runner.md`](docs/self-hosted-runner.md).
- Refreshed `Cargo.lock` and raised minimum versions for security-patched
  dependencies: `ammonia` 4.2.7, `rusqlite` 0.41.1 (`libsqlite3-sys` 0.39.1),
  `rmcp` 3.17.0 (with the `ServerInfo` → `ServerConfig` rename), `rustls`
  0.23.49, `rustls-webpki` 0.103.17, `tokio` 1.55.0, `serde_json` 1.0.157,
  `url` 2.5.9, `cookie` 0.18.4, and `webpki-root-certs` 1.0.12. This clears all
  current RustSec advisories.
- Removed the stale `cargo-deny` advisory ignore list; `advisory-not-detected`
  warnings showed every entry no longer matched a crate. Any future exception
  must name a specific non-vulnerability advisory and the crate that pulls it
  in.
- CI and release workflows pin GitHub Actions to commit SHAs, use current
  action majors, restrict release-profile platform builds to `main` and manual
  dispatches, and gate releases on the full quality suite including the browser
  tests, dependency audit, and generated-artifact drift checks.
- Added `pnpm check:all` (cross-platform Node runner), `pnpm check:versions`
  (manifest and tag consistency), pinned Rust 1.100.1, and removed the unused
  `anyhow` dependency from `nb-core`.
- Moved the original engineering plan to `docs/archive/`, stopped tracking
  local agent planning files, and added README screenshots, `SECURITY.md`,
  `CONTRIBUTING.md`, issue forms, and a pull request template.
- The release workflow writes GitHub Release notes from this changelog, opens
  a single draft before the platform matrix runs, and uploads `SHA256SUMS`
  after Linux, macOS (Apple silicon and Intel), and Windows bundles succeed.
  The README documents how to open unsigned macOS and Windows builds.
- Bumped `zbus` to 5.19.2, `zvariant` to 5.15.2, and `field-offset` from the
  yanked 0.3.7 release to 0.3.8 so `cargo deny check` clears
  RUSTSEC-2026-0724, RUSTSEC-2026-0740, RUSTSEC-2026-0741, and the
  yanked-crate error.

### Fixed

- Fixed the WebKit Playwright project's `testMatch` regex so it only loads the
  security spec file, not `e2e/security/server.mjs`. Loading the fixture server
  as a test started a second harness and failed the browser suite with
  `EADDRINUSE` on port 1427.
- Preview task checkboxes now edit the open buffer and its draft instead of
  writing older on-disk text, so unsaved typing is not discarded. The host
  command is draft-aware as well and only clears a saved draft when no newer
  keystroke has replaced it.
- Filesystem, index, keychain, rendering, and change-set commands run off the
  main thread, and index queries use a dedicated read-only WAL connection so
  searches never wait behind a full scan.
- `trust_grant` reports the effective trust level for the granted scope rather
  than the vault root's level.
- A top-level error boundary reports render failures with a recovery screen
  instead of leaving a blank window.
- CI now verifies that generated TypeScript IPC types match their Rust source.

### Security

- Replaced yanked `field-offset` 0.3.7 with 0.3.8. gtk 0.19 (via Tauri on
  Linux) takes `^0.3`; 0.3.2–0.3.7 were yanked on 2026-12-27 after a soundness
  fix: `FieldOffset<T, U>` is invariant in both parameters again so safe code
  cannot write a reference into a field that outlives it. gtk only reads the
  byte offset of template children and does not call `apply_mut`.
- Bumped the transitive `zbus` and `zbus_macros` lockfile pins from 5.19.0 to
  5.19.2, `zvariant` from 5.15.1 to 5.15.2, and `zvariant_utils` from 4.2.0 to
  4.2.1. This remediates
  [RUSTSEC-2026-0724](https://rustsec.org/advisories/RUSTSEC-2026-0724)
  ([GHSA-pw6x-mf6v-82h4](https://github.com/z-galaxy/zbus/security/advisories/GHSA-pw6x-mf6v-82h4)),
  [RUSTSEC-2026-0740](https://rustsec.org/advisories/RUSTSEC-2026-0740), and
  [RUSTSEC-2026-0741](https://rustsec.org/advisories/RUSTSEC-2026-0741). Pulled
  in through `tauri-plugin-opener`.
- Folder `_note.css` stylesheets now force a confirmation in every agent mode,
  like `_note.tailwind.css`, because both can change how notes and diffs are
  displayed.
- All filesystem access goes through one path validator that rejects `..`,
  absolute paths, drive letters, UNC prefixes, NUL bytes, Windows reserved
  names, trailing dots and spaces, and symlinks leaving the vault.
- Writes are atomic and version-checked; agent writes are snapshotted first.
- Authorization is decided in Rust from user settings. Model output and note
  content cannot alter it.
- No command returns a provider key.

[Unreleased]: https://github.com/NovrusShehaj/NoteBrowse/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/NovrusShehaj/NoteBrowse/releases/tag/v0.1.0
