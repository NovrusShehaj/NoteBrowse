# Development

## Toolchain

| Tool | Version                                                                |
| ---- | ---------------------------------------------------------------------- |
| Node | 22                                                                     |
| pnpm | 11.20.0 (via `packageManager` in `package.json`)                       |
| Rust | 1.100.1 (pinned in `rust-toolchain.toml`), with `rustfmt` and `clippy` |

Tauri needs platform dependencies. On Debian or Ubuntu:

```bash
sudo apt-get install -y libwebkit2gtk-4.1-dev libappindicator3-dev \
  librsvg2-dev patchelf libglib2.0-dev
```

macOS needs Xcode command-line tools; Windows needs the MSVC build tools and
WebView2 (present on Windows 11).

## Running

```bash
pnpm install
pnpm dev
```

`NB_DEVTOOLS=1` opens the webview devtools on start in a debug build.
`NB_CACHE_DIR` overrides where the index and compiled styles are cached, which
is useful when you want a scratch vault to have a scratch index.

## The quality gates

Run these quality gates before a commit:

```bash
pnpm check                                          # format, lint, typecheck, versions, unit tests
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
pnpm --filter @notebrowse/desktop exec playwright test
```

`pnpm check` is `prettier --check`, `eslint`, `tsc --noEmit` across every
workspace package, `scripts/check-versions.mjs`, and `vitest run`.

`pnpm check:all` runs the whole local CI set in one cross-platform command:
`pnpm check`, `cargo fmt --check`, `cargo clippy`, `cargo test`, a benchmark
compile, and `cargo deny check` when `cargo-deny` is installed. The Playwright
suite is separate.

## The test suites

| Suite                                      | What it covers                                                                                                              |
| ------------------------------------------ | --------------------------------------------------------------------------------------------------------------------------- |
| `cargo test -p nb-core`                    | The path gate, atomic IO, rendering and sanitizing, the index, the style cascade, the policy engine, change sets            |
| `cargo test -p nb-mcp`                     | The MCP policy, schema parity, and a conformance suite that drives a real server with a real client over an in-process pipe |
| `cargo test -p notebrowse-app`             | The network gateway's host pinning and secret handling, and the agent command layer                                         |
| `vitest`                                   | The agent loop, provider adapters against captured wire fixtures, the tool registry, stores, and the command registry       |
| `playwright e2e/security`                  | The preview sandbox: cross-origin access, network, IPC, navigation — all asserted to **fail**                               |
| `playwright e2e/app`                       | The real application against a mocked host: axe, keyboard navigation, focus management                                      |
| `cargo test -p nb-core --test performance` | The §22 targets, as assertions with loose thresholds                                                                        |
| `cargo bench -p nb-core`                   | The same operations, measured precisely                                                                                     |

A note on the security suite: it contains a **positive control** — a beacon that
must fire in Scripts mode. Without it, "everything was blocked" and "the fixture
never loaded" look identical.

## Generated code

The IPC contract is generated from the Rust types:

```bash
pnpm gen:types
```

This runs `cargo test` with the `ts` feature, lets ts-rs write one file per type
into `packages/shared-types/src/generated`, builds a barrel, and formats the
result. The output is checked in so the frontend typechecks without Rust.

Two things to know when adding a type:

- ts-rs only emits a type that carries `#[ts(export)]`. Without it you get
  nothing and no error.
- `i64` and `u64` map to `bigint` by default, which is wrong for anything that
  crosses JSON. Annotate them `#[cfg_attr(feature = "ts", ts(type = "number"))]`.

The preview shim and the security fixtures are also generated artefacts, and CI
rebuilds both and fails on a diff:

```bash
pnpm --filter @notebrowse/preview-shim build
cargo run -q -p nb-core --example preview_fixtures
```

## Building a release

```bash
bash scripts/build-sidecar.sh    # the MCP server, named for the target triple
pnpm --filter @notebrowse/desktop exec tauri build --config src-tauri/tauri.bundle.conf.json
```

`externalBin` lives in `tauri.bundle.conf.json` rather than the base config, so
ordinary `cargo test` / clippy runs do not require the sidecar. Passing
`--config` is what actually copies `notebrowse-mcp` into the bundle.

Tauri resolves the `externalBin` entry by appending the target triple, so the
sidecar must be at `apps/desktop/src-tauri/binaries/notebrowse-mcp-<triple>`.
The script derives the triple from `rustc -vV` rather than having it typed.

Releases are cut by pushing a `v*` tag (or dispatching the workflow with an
existing tag), which runs `.github/workflows/release.yml`: the full quality
gates (including the browser suite, dependency audit, and generated-artifact
drift checks), then a bundle per platform into a **draft** GitHub Release. The
workflow checks `scripts/check-versions.mjs --tag` (tag and every manifest
agree) and `scripts/changelog-release-notes.mjs --tag` (this version has a
non-empty section in `CHANGELOG.md`). A prerelease tag such as `v0.2.0-rc.1`
needs its own `## [0.2.0-rc.1]` heading; it does not fall back to Unreleased.
A `Create draft release` job opens one draft (so the four platform jobs cannot
race two drafts for the same tag), then each platform uploads into that draft.
After every bundle succeeds, a checksums job attaches `SHA256SUMS` if at least
four installer files are present. The workflow does not publish the GitHub
Release; that last click is manual.

### Cutting the first tagged release (owner)

Do not tag from a pull request. After the release-prep change is on `main`:

1. Confirm `CHANGELOG.md` has a dated `## [0.1.0]` section and that
   `[Unreleased]` does not still hold those notes. Update the date if you tag
   on a later day.
2. `node scripts/check-versions.mjs --tag v0.1.0`
3. `node scripts/changelog-release-notes.mjs --tag v0.1.0 --check`
4. Optional: dispatch the Release workflow on a throwaway tag that has a
   matching `CHANGELOG.md` section, confirm one draft, four platforms, and
   `SHA256SUMS`, then delete that tag and draft. Do this before `v0.1.0`.
5. Annotated tag and push, **or** create the tag locally and dispatch the
   Release workflow with that tag:

   ```bash
   git tag -a v0.1.0 -m "NoteBrowse 0.1.0"
   git push origin v0.1.0
   ```

6. Wait for the Release workflow. It creates a draft with installers and
   `SHA256SUMS`; it does not publish.
7. Review the draft on
   [Releases](https://github.com/NovrusShehaj/NoteBrowse/releases), then publish
   it in the GitHub UI.

Builds stay unsigned until a later signing/notarization pass.

## Platform notes

**macOS.** Running `target/debug/notebrowse-app` directly shows "web content
process terminated" — the raw binary is not a bundle, so the webview cannot find
the app's resources. Use `pnpm dev` for development and
`pnpm --filter @notebrowse/desktop exec tauri build --config src-tauri/tauri.bundle.conf.json`
for a `.app`.

**Windows.** The path tests cover reserved names and trailing dots on every
platform, but rename semantics genuinely differ; CI runs the Rust suite on all
three. If Smart App Control is enabled it can block unsigned build-script and
test binaries executed from `target/` (`An Application Control policy has
blocked this file`). Run the Rust gates from WSL, or disable Smart App Control
for development; frontend commands are unaffected.

**Linux.** Preview rendering goes through WebKitGTK. The Playwright security
suite runs in Chromium by default, and on CI also in Playwright's WebKit
engine (`NB_WEBKIT=1`). That proves CSP, sandbox attributes, and the sanitiser
on a WebKit engine. It is not a packaged Tauri window. Ubuntu CI jobs can be
moved onto a local self-hosted runner; see
[self-hosted-runner.md](self-hosted-runner.md).

### macOS preview isolation checklist (NB-024)

Run `pnpm dev`, open a vault that contains a hostile HTML note (or copy
`apps/desktop/e2e/security/fixtures/` into one), and in the preview:

1. Trust level **Static**: scripts and inline handlers do not run (no beacon,
   no `alert`).
2. From the application console (not the preview), `iframe.contentDocument`
   is `null` and reading `iframe.contentWindow.location` throws.
3. In the preview console, `window.__TAURI_INTERNALS__` is `undefined`.
4. Raise trust to **Scripts**: the positive-control beacon in the fixture
   _does_ fire, still without reaching the app origin or Tauri IPC.
5. Confirm the iframe's `sandbox` attribute never includes `allow-same-origin`.

An MCP write is a normal filesystem write. `cargo test -p nb-mcp --test watcher_bridge`
checks that `write_note` is visible to the same `VaultWatcher` the app uses.

## Conventions

- **One path gate.** If you find yourself writing `Path::join` on something a
  user or a model supplied, use `VaultRoot::resolve` instead.
- **One `invoke` site.** New commands get a wrapper in
  `apps/desktop/src/ipc/commands.ts`; nothing else calls `invoke`.
- **Tests that attack.** A security control is not done because it looks right.
  Write the test that tries to get past it.
- **Don't weaken a failing test** to match an implementation. If the test is
  asserting the right property, fix the implementation.

Settings tests cover live OS theme changes, appearance CSS variables, canonical
host replies, and debounced writes. The native close handshake flushes pending
settings before `app_finish_close` destroys the window. Startup creates the
configured window in Rust so a document-start theme script runs before React;
the renderer CSP is unchanged. Probe tests use local recorders, never live
provider credentials. The app accessibility harness mocks key status/hints and
`net_probe` without storing raw keys.
