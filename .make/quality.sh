#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
cd "$REPO_ROOT/mojave"

cargo fmt --all -- --check
"$SCRIPT_DIR/lint.sh"
"$SCRIPT_DIR/test-all.sh"
"$SCRIPT_DIR/isolation.sh"
