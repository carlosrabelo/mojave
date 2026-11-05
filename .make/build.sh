#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$REPO_ROOT/mojave"

PROFILE="${1:-release}"
case "$PROFILE" in
  debug)
    RELEASE_FLAGS=()
    ;;
  release)
    RELEASE_FLAGS=(--release)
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
