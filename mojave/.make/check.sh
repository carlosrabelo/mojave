#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT_DIR"

if grep -q '^\[workspace\]' Cargo.toml; then
  cargo check --workspace
else
  cargo check
fi
