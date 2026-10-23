#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

if ! command -v grcov >/dev/null 2>&1; then
  echo "grcov is not installed." >&2
  exit 1
fi

cd "$REPO_ROOT/mojave"

profraw="$(mktemp -d)"
trap 'rm -rf "$profraw"' EXIT

export CARGO_INCREMENTAL=0
export RUSTFLAGS="${RUSTFLAGS:-} -C instrument-coverage"
export LLVM_PROFILE_FILE="$profraw/mojave-%p-%m.profraw"

if grep -q '^\[workspace\]' Cargo.toml; then
  cargo test --workspace --all-targets --features test-support
else
  cargo test --all-targets --features test-support
fi

target_dir="$(cargo metadata --format-version 1 --no-deps | python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])')"

rm -rf "$REPO_ROOT/coverage"
grcov "$profraw" \
  --binary-path "$target_dir/debug" \
  --binary-path "$target_dir/debug/deps" \
  -s "$REPO_ROOT/mojave" \
  -t html \
  --branch \
  --ignore-not-existing \
  -o "$REPO_ROOT/coverage"
