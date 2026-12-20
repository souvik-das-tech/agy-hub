#!/usr/bin/env bash
# Build a .deb from the release binary.  Usage: packaging/linux/build-deb.sh [version]
set -euo pipefail
cd "$(dirname "$0")/../.."
VERSION="${1:-1.1}"; [[ "$VERSION" =~ ^[0-9][0-9.]*$ ]] || VERSION=1.1
ARCH="$(dpkg --print-architecture)"
BIN="app/target/release/agy-hub"
[ -x "$BIN" ] || { echo "Build first: (cd app && cargo build --release)"; exit 1; }

PKG="dist/agy-hub_${VERSION}_${ARCH}"
rm -rf "$PKG"
install -Dm755 "$BIN" "$PKG/usr/bin/agy-hub"
install -Dm644 packaging/linux/agy-hub.desktop "$PKG/usr/share/applications/agy-hub.desktop"
install -Dm644 agy.png "$PKG/usr/share/icons/hicolor/256x256/apps/agy-hub.png"

mkdir -p "$PKG/DEBIAN"
cat > "$PKG/DEBIAN/control" <<CTRL
Package: agy-hub
Version: ${VERSION}
Section: utils
Priority: optional
Architecture: ${ARCH}
Depends: libwebkit2gtk-4.1-0, libgtk-3-0
Maintainer: Souvik Das
Description: Desktop shell for the Antigravity (agy) hub
 Native window for the agy hub UI with a floating Picture-in-Picture prompt,
 always-on-top and adjustable opacity. Requires the Antigravity CLI (agy).
CTRL

dpkg-deb --build --root-owner-group "$PKG" "dist/agy-hub_${VERSION}_${ARCH}.deb"
echo "Built dist/agy-hub_${VERSION}_${ARCH}.deb"
