#!/usr/bin/env bash
# NB-080 — build `notebrowse-mcp` and place it where Tauri expects a sidecar.
#
# Tauri resolves an `externalBin` entry by appending the *target triple* of the
# build to the path, so the binary must be named `notebrowse-mcp-<triple>`.
# Getting that wrong fails at bundle time with a file-not-found that does not
# say which name it wanted, so the triple is derived here rather than typed.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT="$ROOT/apps/desktop/src-tauri/binaries"

# An explicit --target wins; otherwise take the host triple rustc reports.
TARGET="${1:-}"
if [ -z "$TARGET" ]; then
  TARGET="$(rustc -vV | awk '/^host: / { print $2 }')"
fi

PROFILE="${PROFILE:-release}"
CARGO_FLAGS=()
[ "$PROFILE" = "release" ] && CARGO_FLAGS+=(--release)
[ -n "${1:-}" ] && CARGO_FLAGS+=(--target "$TARGET")

echo "==> building notebrowse-mcp for $TARGET ($PROFILE)"
cargo build -p nb-mcp --bin notebrowse-mcp "${CARGO_FLAGS[@]}"

if [ -n "${1:-}" ]; then
  BUILT="$ROOT/target/$TARGET/$PROFILE/notebrowse-mcp"
else
  BUILT="$ROOT/target/$PROFILE/notebrowse-mcp"
fi

EXT=""
case "$TARGET" in *windows*) EXT=".exe" ;; esac
[ -f "$BUILT$EXT" ] || BUILT="$BUILT"
SRC="$BUILT$EXT"

if [ ! -f "$SRC" ]; then
  echo "error: expected $SRC to exist after the build" >&2
  exit 1
fi

mkdir -p "$OUT"
DEST="$OUT/notebrowse-mcp-$TARGET$EXT"
cp "$SRC" "$DEST"
chmod +x "$DEST"
echo "==> $DEST"
