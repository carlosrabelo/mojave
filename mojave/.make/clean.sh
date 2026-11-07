#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
BUILD_DIR="${BUILD_DIR:-$ROOT_DIR/bin}"
cd "$ROOT_DIR"

cargo clean
rm -rf "$BUILD_DIR" "$ROOT_DIR/dist"
mkdir -p "$BUILD_DIR"
touch "$BUILD_DIR/.gitkeep"
