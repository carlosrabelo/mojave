#!/usr/bin/env bash
set -euo pipefail

PACKAGE_NAME="${PACKAGE_NAME:-mojave}"
ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
GIT_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
BUILD_DIR="${BUILD_DIR:-$ROOT_DIR/bin}"
BINARIES=(mojave-tty mojave-sdl mojave-qt)
DIST_DIR="$ROOT_DIR/dist"
STAGE="$DIST_DIR/deb-root"

VERSION="${VERSION:-$(git -C "$GIT_ROOT" describe --tags --always --dirty 2>/dev/null || echo 0.0.0)}"
# Debian versions cannot have a leading "v" and must start with a digit.
VERSION="${VERSION#v}"
case "$VERSION" in
  [0-9]*) ;;
  *) VERSION="0.0.0+${VERSION}" ;;
esac
ARCH="$(dpkg --print-architecture 2>/dev/null || echo amd64)"
MAINTAINER="${MAINTAINER:-$(git -C "$GIT_ROOT" config user.email 2>/dev/null || echo unknown@localhost)}"
MAINTAINER_NAME="${MAINTAINER_NAME:-$(git -C "$GIT_ROOT" config user.name 2>/dev/null || echo Unknown)}"
DESCRIPTION="${DESCRIPTION:-Cycle-driven emulator for several 8-bit computers}"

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

if ! command -v dpkg-deb >/dev/null 2>&1; then
  echo "error: dpkg-deb not found (install dpkg)" >&2
  exit 1
fi

rm -rf "$STAGE"
for name in "${BINARIES[@]}"; do
  install -D -m 755 "$BUILD_DIR/$name" "$STAGE/usr/bin/$name"
done
mkdir -p "$STAGE/DEBIAN"

cat >"$STAGE/DEBIAN/control" <<EOF
Package: ${PACKAGE_NAME}
Version: ${VERSION}
Section: utils
Priority: optional
Architecture: ${ARCH}
Maintainer: ${MAINTAINER_NAME} <${MAINTAINER}>
Description: ${DESCRIPTION}
 Emulator binaries: mojave-tty, mojave-sdl, and mojave-qt.
EOF

OUT="${DIST_DIR}/${PACKAGE_NAME}_${VERSION}_${ARCH}.deb"
mkdir -p "$DIST_DIR"
dpkg-deb --root-owner-group --build "$STAGE" "$OUT"
rm -rf "$STAGE"

echo "Package ready: $OUT"
echo "Install with: sudo dpkg -i $OUT"
