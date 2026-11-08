#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
BUILD_DIR="${BUILD_DIR:-$ROOT_DIR/bin}"
BINARIES=(mojave-tty mojave-sdl mojave-qt)

# Prefer the invoking user's home when running under sudo.
user_home() {
  if [ "$(id -u)" -eq 0 ] && [ -n "${SUDO_USER:-}" ] && [ "$SUDO_USER" != "root" ]; then
    getent passwd "$SUDO_USER" | cut -d: -f6
    return
  fi
  echo "${HOME}"
}

if [ -n "${PREFIX:-}" ]; then
  INSTALL_DIR="${PREFIX%/}/bin"
else
  INSTALL_DIR="$(user_home)/.local/bin"
fi

missing=0
for name in "${BINARIES[@]}"; do
  if [ ! -x "$BUILD_DIR/$name" ]; then
    echo "error: missing binary: $BUILD_DIR/$name" >&2
    missing=1
  fi
done
if [ "$missing" -ne 0 ]; then
  echo "hint:  run make build first" >&2
  exit 1
fi

UH="$(user_home)"

install_one() {
  local src="$1"
  local dest="$2"
  if [ "$(id -u)" -eq 0 ] && [ -n "${SUDO_USER:-}" ] && [ "$SUDO_USER" != "root" ]; then
    case "$INSTALL_DIR" in
      "$UH" | "$UH"/*)
        sudo -u "$SUDO_USER" install -D -m 755 "$src" "$dest"
        ;;
      *)
        install -D -m 755 "$src" "$dest"
        ;;
    esac
  elif [ -w "$(dirname "$INSTALL_DIR")" ] 2>/dev/null || [ -w "$INSTALL_DIR" ] 2>/dev/null; then
    install -D -m 755 "$src" "$dest"
  else
    echo "Destination not writable; using sudo for install only..."
    sudo install -D -m 755 "$src" "$dest"
  fi
  echo "Installed: $dest"
}

for name in "${BINARIES[@]}"; do
  install_one "$BUILD_DIR/$name" "$INSTALL_DIR/$name"
done
