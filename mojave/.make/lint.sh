#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT_DIR"

if ! cargo clippy --version >/dev/null 2>&1; then
  echo "cargo clippy is not installed." >&2
  exit 1
fi

if grep -q '^\[workspace\]' Cargo.toml; then
  cargo clippy --workspace --all-targets --features test-support -- -D warnings
else
  cargo clippy --all-targets -- -D warnings
fi
