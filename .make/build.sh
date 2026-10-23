#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$REPO_ROOT/mojave"

if grep -q '^\[workspace\]' Cargo.toml; then
  cargo build --workspace
else
  cargo build
fi
