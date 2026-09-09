#!/usr/bin/env bash
# Run the automated test suites, then start the desktop app for local use.
#
# Usage:
#   bash scripts/test-and-dev.sh
#   bash scripts/test-and-dev.sh --skip-tests
#
# Tests must pass before the window opens. `--skip-tests` is for a second
# launch in the same session when you already know the suites are green.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

step() { printf '\n\033[1;36m==> %s\033[0m\n' "$1"; }

# Vite is pinned to 1420 with strictPort (Tauri's devUrl). A previous
# `tauri dev` can leave the frontend server running after cargo exits.
free_vite_port() {
  local port=1420
  local pid cmd parent parent_cmd i
  pid="$(lsof -nP -tiTCP:"$port" -sTCP:LISTEN 2>/dev/null | head -n1 || true)"
  [[ -z "$pid" ]] && return 0

  cmd="$(ps -p "$pid" -o command= 2>/dev/null || true)"
  if [[ "$cmd" != *"$ROOT"* || "$cmd" != *vite* ]]; then
    echo "port $port is already in use by pid $pid" >&2
    echo "$cmd" >&2
    echo "stop that process, then retry" >&2
    exit 1
  fi

  parent="$(ps -p "$pid" -o ppid= | tr -d ' ')"
  parent_cmd="$(ps -p "$parent" -o command= 2>/dev/null || true)"
  printf 'stopping leftover Vite on port %s (pid %s)\n' "$port" "$pid"
  kill "$pid" 2>/dev/null || true
  if [[ "$parent_cmd" == *pnpm* && "$parent_cmd" == *@notebrowse/desktop* ]]; then
    kill "$parent" 2>/dev/null || true
  fi

  for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20; do
    if ! lsof -nP -tiTCP:"$port" -sTCP:LISTEN >/dev/null 2>&1; then
      return 0
    fi
    sleep 0.1
  done

  echo "port $port is still in use after stopping pid $pid" >&2
  exit 1
}

SKIP_TESTS=0
for arg in "$@"; do
  case "$arg" in
    --skip-tests) SKIP_TESTS=1 ;;
    -h | --help)
      sed -n '2,10p' "$0"
      exit 0
      ;;
    *)
      echo "unknown argument: $arg" >&2
      echo "usage: $0 [--skip-tests]" >&2
      exit 2
      ;;
  esac
done

if [[ "$SKIP_TESTS" -eq 0 ]]; then
  step "Vitest"
  pnpm test

  step "cargo test"
  cargo test --workspace

  step "Playwright"
  if ! pnpm --filter @notebrowse/desktop exec playwright test; then
    echo "note: if Playwright could not find a browser, install one with:" >&2
    echo "      pnpm --filter @notebrowse/desktop exec playwright install chromium" >&2
    exit 1
  fi

  printf '\n\033[1;32mAll tests passed. Starting the app.\033[0m\n'
else
  printf '\n\033[1;33mSkipping tests.\033[0m\n'
fi

step "pnpm dev"
free_vite_port
exec pnpm dev
