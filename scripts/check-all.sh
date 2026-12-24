#!/usr/bin/env bash
# Thin wrapper for convenience. The cross-platform implementation lives in
# scripts/check-all.mjs and is also available as `pnpm check:all`.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

exec node scripts/check-all.mjs "$@"
