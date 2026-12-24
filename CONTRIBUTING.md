# Contributing to NoteBrowse

Thanks for helping improve NoteBrowse. The app is a Tauri 2 desktop
application: a React/TypeScript webview with no privileged access, a Rust host
that owns filesystem, preview, secrets, and network policy, a shared Rust core
(`nb-core`), and a standalone MCP server.

## Setup

Requirements:

- Node.js 22 and pnpm 11.20.0 (pinned in `package.json`);
- Rust 1.100.1 via `rust-toolchain.toml`, with `rustfmt` and `clippy`;
- Tauri platform dependencies — see [`docs/development.md`](docs/development.md).

```bash
pnpm install
pnpm dev
```

## Before you open a pull request

```bash
pnpm check
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
pnpm --filter @notebrowse/desktop exec playwright test
```

`pnpm check:all` runs the lint, typecheck, unit-test, Rust, benchmark-compile,
and (when installed) `cargo-deny` gates in one cross-platform command. The
Playwright browser suites are separate because they need installed browsers;
the browser job runs Chromium and a WebKit security pass in CI.

On Windows, Smart App Control can block unsigned build-script and test
binaries executed from `target/`. If cargo fails with
`An Application Control policy has blocked this file`, run the Rust commands
from WSL, or disable Smart App Control for development. Frontend commands are
unaffected.

## Conventions

The short version:

- **One path gate.** Untrusted paths go through `VaultRoot::resolve`. Never
  `Path::join` user, note, or model input.
- **One `invoke` site.** New host commands get a typed wrapper in
  `apps/desktop/src/ipc/commands.ts`.
- **Propose, then apply.** Agent tools never write the vault directly; change
  sets are reviewed, re-authorised in Rust, snapshotted, and undoable.
- **Preview isolation is load-bearing.** No `srcdoc`, no
  `dangerouslySetInnerHTML` for vault content, no `allow-same-origin` on the
  preview frame.
- **Security controls need tests that attack them.** See
  [`docs/development.md`](docs/development.md).

Read [`docs/CONTRIBUTING.md`](docs/CONTRIBUTING.md) for the longer list,
[`docs/architecture.md`](docs/architecture.md) for how the pieces fit, and
[`docs/security-model.md`](docs/security-model.md) before changing a trust
boundary.

## Pull requests

- Branch from `main`, keep changes focused, and fill in the PR template.
- Run the gates above (or let CI run them) before requesting review.
- Do not commit secrets, `.sqlite` indexes, or `src-tauri/binaries/`.
- Regenerate checked-in artifacts when their inputs change:
  `pnpm gen:types`, `pnpm --filter @notebrowse/preview-shim build`, and
  `cargo run -q -p nb-core --example preview_fixtures`.

## Reporting security issues

Please follow [`SECURITY.md`](SECURITY.md) and use a private advisory rather
than a public issue.

## License

By contributing, you agree that your contributions are licensed under the MIT
License (see [`LICENSE`](LICENSE)).
