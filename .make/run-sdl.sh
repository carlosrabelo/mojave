#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
CALLER="$(pwd)"
cd "$REPO_ROOT/mojave"

cargo build -q -p mojave-sdl

if [ -n "${CARGO_TARGET_DIR:-}" ]; then
  case "$CARGO_TARGET_DIR" in
    /*) TARGET_DIR="$CARGO_TARGET_DIR" ;;
    *) TARGET_DIR="$REPO_ROOT/mojave/$CARGO_TARGET_DIR" ;;
  esac
else
  TARGET_DIR="$REPO_ROOT/mojave/target"
fi

cd "$CALLER"
exec "$TARGET_DIR/debug/mojave-sdl" "$@"
