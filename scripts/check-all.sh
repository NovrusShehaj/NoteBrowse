#!/usr/bin/env bash
# Everything the CI runs, in one command.
#
# No step is allowed to fail quietly: `set -e` plus an explicit summary, and no
# `|| true` anywhere. A gate that cannot fail is not a gate.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

step() { printf '\n\033[1;36m==> %s\033[0m\n' "$1"; }

step "Prettier"
pnpm fmt:check

step "ESLint"
pnpm lint

step "TypeScript"
pnpm typecheck

step "Vitest"
pnpm test

step "cargo fmt"
cargo fmt --all -- --check

step "cargo clippy"
cargo clippy --workspace --all-targets -- -D warnings

step "cargo test"
cargo test --workspace

if command -v cargo-deny >/dev/null 2>&1; then
  step "cargo deny"
  cargo deny check
else
  echo "note: cargo-deny is not installed; skipping the supply-chain check." >&2
  echo "      install it with: cargo install cargo-deny" >&2
fi

printf '\n\033[1;32mAll checks passed.\033[0m\n'
