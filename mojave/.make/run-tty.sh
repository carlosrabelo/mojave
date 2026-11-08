#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
CALLER="$(pwd)"

if [ -n "${CARGO_TARGET_DIR:-}" ]; then
  case "$CARGO_TARGET_DIR" in
    /*) TARGET_DIR="$CARGO_TARGET_DIR" ;;
    *) TARGET_DIR="$ROOT_DIR/$CARGO_TARGET_DIR" ;;
  esac
else
  TARGET_DIR="$ROOT_DIR/target"
fi

cd "$CALLER"
exec "$TARGET_DIR/debug/mojave-tty" "$@"
