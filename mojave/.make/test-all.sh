#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT_DIR"

if grep -q '^\[workspace\]' Cargo.toml; then
  cargo test --workspace --all-targets --features test-support
else
  cargo test --all-targets --features test-support
fi
