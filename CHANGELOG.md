# Changelog

All notable changes to NoteBrowse are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[semantic versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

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

### Security

- All filesystem access goes through one path validator that rejects `..`,
  absolute paths, drive letters, UNC prefixes, NUL bytes, Windows reserved
  names, trailing dots and spaces, and symlinks leaving the vault.
- Writes are atomic and version-checked; agent writes are snapshotted first.
- Authorization is decided in Rust from user settings. Model output and note
  content cannot alter it.
- No command returns a provider key.
