#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
cd "$ROOT_DIR"

cargo fmt --all -- --check
"$SCRIPT_DIR/lint.sh"
"$SCRIPT_DIR/test-all.sh"
"$SCRIPT_DIR/isolation.sh"
