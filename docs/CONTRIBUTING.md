# Contributing to NoteBrowse

## Setup

| Tool | Version                                                               |
| ---- | --------------------------------------------------------------------- |
| Node | 22                                                                    |
| pnpm | 11.20.0 (see `packageManager` in the root `package.json`)             |
| Rust | 1.100.1, pinned in `rust-toolchain.toml`, with `rustfmt` and `clippy` |

```bash
pnpm install
pnpm dev
```

`pnpm dev` is the supported way to run the desktop app. There is no `pnpm tauri`
script at the repository root.

## Before you open a pull request

```bash
pnpm check
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
pnpm --filter @notebrowse/desktop exec playwright test
```

`pnpm check:all` runs the local format, lint, typecheck, version, unit-test,
Rust, and (when installed) `cargo-deny` gates on any platform.
`scripts/check-all.sh` is a thin wrapper for the same command. The Playwright
suite and the generated-artifact drift checks are separate and run in CI.

On Windows, Smart App Control can block unsigned build-script and test
binaries executed from `target/`. If cargo fails with
`An Application Control policy has blocked this file`, run the Rust gates from
WSL or disable Smart App Control for development; frontend commands are
unaffected.

## Conventions

- **One path gate.** Untrusted paths go through `VaultRoot::resolve`. Do not
  `Path::join` on UI or model input.
- **One `invoke` site.** New host commands get a wrapper in
  `apps/desktop/src/ipc/commands.ts`.
- **Propose, then apply.** Agent tools must not write the vault. Change sets
  are reviewed in the UI and authorised again in Rust.
- **No `srcdoc`, no `allow-same-origin`** on the preview iframe.
- Do not commit secrets, `.sqlite` indexes, or `src-tauri/binaries/`.

See [`docs/development.md`](development.md) for the toolchain, generated code,
and platform notes.
