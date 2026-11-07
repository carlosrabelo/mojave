#!/usr/bin/env bash
# Install the Debian assemblers used for guest Z80 and 6502 programs.
set -euo pipefail

if ! command -v apt-get >/dev/null 2>&1; then
  echo "install-tools: apt-get is required" >&2
  exit 1
fi

# z80asm assembles Z80 guests. cc65 provides ca65 and ld65 for 6502 guests.
# sjasmplus is an accepted Z80 assembler and is not in Debian apt.
packages=(z80asm cc65)

run_apt() {
  DEBIAN_FRONTEND=noninteractive apt-get update
  DEBIAN_FRONTEND=noninteractive apt-get install -y "${packages[@]}"
}

if [ "$(id -u)" -eq 0 ]; then
  run_apt
else
  sudo DEBIAN_FRONTEND=noninteractive apt-get update
  sudo DEBIAN_FRONTEND=noninteractive apt-get install -y "${packages[@]}"
fi

echo "Installed ${packages[*]}."
echo "z80asm assembles Z80 programs. cc65 provides ca65 and ld65 for 6502."
