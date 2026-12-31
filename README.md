# NoteBrowse

[![CI](https://github.com/NovrusShehaj/NoteBrowse/actions/workflows/ci.yml/badge.svg)](https://github.com/NovrusShehaj/NoteBrowse/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Status: pre-release](https://img.shields.io/badge/status-pre--release-orange.svg)](#status)

A local-first desktop notes application. Vaults are ordinary folders of Markdown
and HTML files — no database, no proprietary format, no lock-in. Notes render in
a sandboxed, browser-style preview; folders can carry their own CSS or Tailwind
styling; and an AI assistant proposes changes you review as a diff before
anything is written.

| Workspace                                                                  | First launch                                                           |
| -------------------------------------------------------------------------- | ---------------------------------------------------------------------- |
| ![NoteBrowse workspace in dark theme](docs/screenshots/workspace-dark.png) | ![NoteBrowse onboarding screen](docs/screenshots/onboarding-light.png) |

## Status

**Pre-release (`0.1.x`).** The features below are implemented and tested. Builds
are not code-signed or notarised. Tagged releases, when published, appear on the
[Releases](https://github.com/NovrusShehaj/NoteBrowse/releases) page with
installers for Linux, macOS, and Windows, plus a `SHA256SUMS` file. See
[`CHANGELOG.md`](CHANGELOG.md) for what has changed.

### Opening unsigned builds

Download `SHA256SUMS` and the installer for your OS from the release, then
check the files you actually downloaded:

```bash
sha256sum -c SHA256SUMS --ignore-missing
```

On macOS:

```bash
shasum -a 256 --ignore-missing -c SHA256SUMS
```

Apple's `shasum` on some macOS versions does not accept `--ignore-missing`. If
the flag is rejected, run `shasum -a 256 -c SHA256SUMS` instead. Lines for
installers you did not download then fail with "FAILED open or read"; that is
expected. Confirm the line for the file you have.

On Windows, in PowerShell, hash the installer you downloaded and compare it to
the matching line in `SHA256SUMS`:

```powershell
Get-FileHash -Algorithm SHA256 the-installer.exe
```

**macOS.** Gatekeeper blocks apps that are not notarised. After copying
`NoteBrowse.app` into `/Applications`, try to open it once so macOS records the
block, then:

1. **macOS 15 Sequoia and later.** Control-click → Open no longer overrides
   Gatekeeper for un-notarised apps. Open **System Settings → Privacy &
   Security**, scroll to the blocked-app message, and choose **Open Anyway**
   (the button is offered for about an hour after the failed launch). Authenticate
   if asked. Later launches of the same build are normal.
2. **macOS 14 and earlier.** In Finder, Control-click (right-click) NoteBrowse
   and choose **Open**, then confirm.
3. If the app is still quarantined after a browser download:

   ```bash
   xattr -dr com.apple.quarantine /Applications/NoteBrowse.app
   ```

Do not turn Gatekeeper off. Apple silicon and Intel have separate downloads;
pick the one that matches the Mac.

**Windows.** SmartScreen warns because the installer is unsigned. On the blue
warning page choose **More info**, then **Run anyway**. If Explorer blocked the
file after download, open its Properties and check **Unblock**. Windows 11
Smart App Control can refuse unsigned installers entirely; if it does, use an
allow for this file rather than turning the feature off globally.

**Linux.** `.deb` and `.AppImage` packages are also unsigned. Verifying
`SHA256SUMS` is the whole check; there is no Gatekeeper-style prompt.

## What it does

**Notes are files.** Markdown (CommonMark + GFM) and HTML, in a folder you
choose. Edit them with NoteBrowse, with Vim, with an agent, or with all three —
the file watcher reconciles changes and raises a conflict rather than losing
work. Front matter you did not write is preserved byte for byte.

**The preview is a real browser context, sandboxed.** Notes render in an iframe
on a separate origin with an opaque origin and a strict CSP. Scripts do not run
by default; when you grant a note the Scripts trust level they run without
network access, and network access is a separate grant that names the domains.
Trust is stored outside the vault, so a vault you downloaded cannot grant itself
anything.

**Folders can be styled.** Drop a `_note.css` or `_note.tailwind.css` into a
folder and every note in it and below is styled by it, root first. Tailwind v4
is compiled in a Web Worker against the classes your notes actually use. These
stylesheets load only into the preview — a hostile one cannot restyle, hide, or
overlay any part of the application.

**Search, links, and backlinks.** SQLite FTS5 with BM25 ranking, a fuzzy quick
open, `[[wikilinks]]` and relative Markdown links, backlinks, unresolved-link
detection, and link rewriting on rename. Typing `[[` completes against the
index, and a link that points at nothing is one click from becoming the note it
was reaching for.

**An assistant that proposes rather than acts.** It reads your vault through
tools and builds a change set. You see the diff, then apply it — atomically,
with a snapshot taken first and an undo that restores from it. Permission modes
run from read-only to full vault; `.notebrowse/` and folder stylesheets always
ask, whatever the mode. API keys live in your OS keychain and never reach the
app's web layer.

**External agents, too.** `notebrowse-mcp` exposes the same vault-aware tools
over the Model Context Protocol, read-only by default.

## Getting started

Requirements: [Node.js 22](https://nodejs.org/), [pnpm 11.20.0](https://pnpm.io/)
(pinned via `packageManager`) and Rust 1.100.1 via `rust-toolchain.toml` with
`rustfmt` and `clippy`, plus the Tauri platform dependencies listed in
[`docs/development.md`](docs/development.md).

```bash
pnpm install
pnpm dev
```

Open or create a vault when the window appears. Any folder works; NoteBrowse
adds a `.notebrowse/` directory for its own settings and touches nothing else.

## Building

```bash
bash scripts/build-sidecar.sh    # the MCP server, bundled with the app
pnpm --filter @notebrowse/desktop exec tauri build --config src-tauri/tauri.bundle.conf.json
```

Installers are written under `apps/desktop/src-tauri/target/release/bundle/`.

## Development

```bash
pnpm check                                   # format, lint, typecheck, versions, unit tests
pnpm check:all                               # local CI gates, cross-platform (incl. Rust + deny)
cargo test --workspace                       # Rust tests
cargo clippy --workspace --all-targets -- -D warnings
pnpm --filter @notebrowse/desktop exec playwright test   # browser and a11y suites
cargo bench -p nb-core                       # performance benchmarks
```

`pnpm check:all` runs the same lint, type, unit, Rust, benchmark-compile, and
supply-chain gates as CI's fast jobs; the Playwright browser suites are run
separately. See [`docs/development.md`](docs/development.md) for the full
toolchain, generated artifacts, and platform notes.

## Documentation

| Document                                   | What it covers                                                  |
| ------------------------------------------ | --------------------------------------------------------------- |
| [Architecture](docs/architecture.md)       | Processes, crates, packages, how a note reaches the screen      |
| [Security model](docs/security-model.md)   | Trust boundaries, the path gate, preview isolation, secrets     |
| [Vault format](docs/vault-format.md)       | What a vault contains, and the conventions agents should follow |
| [AI integration](docs/ai-integration.md)   | The assistant, the MCP server, client configuration             |
| [Development](docs/development.md)         | Toolchain, commands, tests, platform notes                      |
| [Contributing](CONTRIBUTING.md)            | Setup, quality gates, and how to land a change                  |
| [Security policy](SECURITY.md)             | How to report a vulnerability privately                         |
| [Shortcuts](docs/shortcuts.md)             | Keyboard reference                                              |
| [Troubleshooting](docs/troubleshooting.md) | When something goes wrong                                       |
| [ADRs](docs/adr/)                          | Why the load-bearing decisions were made                        |

## Security

The short version:

- Every path from the UI, an agent, or an MCP client enters the filesystem
  through one validator, and never any other way.
- Note content renders on a separate origin, in a sandbox without
  `allow-same-origin`, with no access to the app's IPC.
- API keys live in the OS keychain. No command returns one; the network gateway
  substitutes them in Rust, checks the destination host, and refuses redirects.
- Authorization is decided in Rust from your settings. Model output and note
  content are data — a note asking for permission is a note, not a request.

The long version is [`docs/security-model.md`](docs/security-model.md). If you
find a vulnerability, please open a private security advisory as described in
[`SECURITY.md`](SECURITY.md) rather than a public issue.

## Contributing

Contributions are welcome. Read [`CONTRIBUTING.md`](CONTRIBUTING.md) for setup
and the quality gates, and [`docs/CONTRIBUTING.md`](docs/CONTRIBUTING.md) for
the architectural conventions and security invariants.

## License

MIT. See [LICENSE](LICENSE).
