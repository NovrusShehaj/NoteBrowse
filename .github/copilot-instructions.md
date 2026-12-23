# NoteBrowse repository instructions

## Project shape

NoteBrowse is a local-first Tauri 2 desktop app. The React 19/TypeScript
webview owns presentation and state; it has no direct filesystem, shell, HTTP,
or keychain access. The Rust host owns privileged operations and exposes the
IPC commands registered by `apps/desktop/src-tauri/src/lib.rs`.

The Rust workspace is split into:

- `crates/nb-core`: shared vault primitives—path validation, atomic/versioned
  file I/O, Markdown/HTML rendering and sanitization, indexing, folder styles,
  policy, and change sets.
- `apps/desktop/src-tauri`: the desktop host, IPC commands, preview protocol,
  secrets/network gateway, app data, and watcher/index orchestration.
- `crates/nb-mcp`: the standalone stdio MCP server, which reuses `nb-core` and
  accesses the same vault model as the app.

The TypeScript packages are:

- `packages/agent-core`: framework-independent agent loop, provider adapters,
  normalized streaming events, tool registry, permissions, and change-set
  orchestration. It must not depend on React, Tauri, or direct I/O.
- `packages/shared-types`: checked-in IPC types generated from Rust with
  `pnpm gen:types`.
- `packages/preview-shim`: the only script intended to run inside the preview
  iframe.

The preview is not part of the application DOM. Rust serves sanitized note
content over the `nbpreview` custom scheme, and the React app loads it in a
sandboxed iframe with an opaque origin. The MCP server is a separate process
that uses the same vault core.

## Toolchain and commands

Use Node 22, pnpm 11.20.0, and Rust 1.100.1 (pinned in `rust-toolchain.toml`)
with `rustfmt` and `clippy`.

```bash
pnpm install
pnpm dev                                      # supported desktop development
pnpm dev:web                                  # Vite-only web development

pnpm check                                    # Prettier check, ESLint, all TS checks, Vitest
pnpm fmt:check
pnpm lint
pnpm typecheck
pnpm test                                     # all Vitest tests
pnpm vitest run apps/desktop/src/ipc/error.test.ts
pnpm vitest run packages/agent-core/src/runner.test.ts -t "test name"
pnpm test:e2e                                 # desktop Playwright suites
pnpm --filter @notebrowse/desktop exec playwright test e2e/security
pnpm --filter @notebrowse/desktop exec playwright test e2e/app/foo.spec.ts -g "test name"

cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test -p nb-core
cargo test -p nb-core --test performance
cargo test -p nb-core path_gate_test_name
cargo bench -p nb-core
```

Before a change is ready, run `pnpm check`, the Rust format/clippy/test
commands, and the Playwright suite when the change touches the desktop UI,
preview, accessibility, or security boundaries. `pnpm check:all` (or
`scripts/check-all.sh`, a wrapper for the same Node script) runs the local
lint, typecheck, version, unit-test, Rust, and (when installed) supply-chain
gates on any platform; the Playwright suite and generated-artifact drift
checks are separate.

Build and generated-artifact commands:

```bash
pnpm -r build
pnpm gen:types
pnpm --filter @notebrowse/preview-shim build
cargo run -q -p nb-core --example preview_fixtures
bash scripts/build-sidecar.sh
pnpm --filter @notebrowse/desktop exec tauri build --config src-tauri/tauri.bundle.conf.json
```

After changing a Rust type exported with `#[ts(export)]`, run `pnpm gen:types`
and commit the generated files. Do not edit
`packages/shared-types/src/generated` by hand. Preview-shim output and security
fixtures are also checked-in generated artifacts; rebuild them when their
inputs change and verify there is no unintended diff.

## Cross-cutting conventions

- **Use the path gate everywhere.** Any path originating in the UI, a note
  link, an agent, MCP, or a resource URI must go through
  `VaultRoot::resolve`. Do not join untrusted input with `Path::join`.
- **Keep IPC centralized.** `apps/desktop/src/ipc/commands.ts` is the only
  TypeScript file that calls Tauri `invoke`. Add a typed wrapper there for each
  new host command; other frontend code calls the wrapper.
- **Keep authorization host-side.** Rust policy decisions use user settings,
  registered tool capabilities, and already-validated paths. Model output and
  note content are data, not authorization. Applying a change set must be
  re-authorized in Rust.
- **Preserve propose-then-apply semantics.** Agent tools accumulate a change
  set; they do not write the vault directly. Applying is a separate reviewed
  action, with snapshots, atomic writes, version/conflict checks, and undo.
- **Preserve preview isolation.** Never use `srcdoc`, `dangerouslySetInnerHTML`
  for vault content, or `allow-same-origin` on the preview iframe. Keep note
  rendering and sanitization in Rust. Validate preview `postMessage` origin,
  source frame, and payload schema before acting.
- **Treat secrets as Rust-only.** Provider keys stay in the OS keychain and
  never enter the webview. Network requests go through the Rust gateway, which
  pins the configured host, restricts method/headers, substitutes credentials,
  and refuses redirects.
- **Keep policy-bearing files protected.** `.notebrowse/`, `_note.css`, and
  `_note.tailwind.css` require a prompt even in full-vault mode. MCP is
  read-only unless explicitly enabled outside the vault, and it must never
  write `.notebrowse/`.
- **Test the attack, not just the happy path.** Security tests intentionally
  assert that scripts, navigation, network, IPC access, path escapes, and
  unauthorized writes fail. The preview security suite also includes a
  positive control proving Scripts mode can run the permitted beacon.
- **Keep the agent core portable.** Implement host operations behind
  `AgentHost`; tests should use plain host doubles and captured provider
  fixtures rather than live credentials or network calls.
- **Respect the shared CodeMirror dependency.** The workspace override pins
  `@codemirror/state` to one version because duplicate private-field-bearing
  classes are incompatible at typecheck time.

For design rationale and boundary details, read
`docs/architecture.md`, `docs/security-model.md`, and `docs/development.md`
before changing cross-layer behavior. For contribution gates and files that
must not be committed, also consult `docs/CONTRIBUTING.md`.
