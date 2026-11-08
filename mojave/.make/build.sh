#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
BUILD_DIR="${BUILD_DIR:-$ROOT_DIR/bin}"
# Headless CLI, SDL window, and Qt shell.
BINARIES=(mojave-tty mojave-sdl mojave-qt)
cd "$ROOT_DIR"

PROFILE="${1:-release}"
case "$PROFILE" in
  debug)
    RELEASE_FLAGS=()
    OUT_DIR="$ROOT_DIR/target/debug"
    ;;
  release)
    RELEASE_FLAGS=(--release)
    OUT_DIR="$ROOT_DIR/target/release"
    ;;
  *)
    echo "usage: build.sh [release|debug]" >&2
    exit 1
    ;;
esac

if grep -q '^\[workspace\]' Cargo.toml; then
  cargo build --workspace "${RELEASE_FLAGS[@]}"
else
  cargo build "${RELEASE_FLAGS[@]}"
fi

if [ "$PROFILE" = "release" ]; then
  mkdir -p "$BUILD_DIR"
  for name in "${BINARIES[@]}"; do
    if [ ! -x "$OUT_DIR/$name" ]; then
      echo "error: missing binary after build: $OUT_DIR/$name" >&2
      exit 1
    fi
    install -m 755 "$OUT_DIR/$name" "$BUILD_DIR/$name"
    echo "Done: $BUILD_DIR/$name"
  done
fi
