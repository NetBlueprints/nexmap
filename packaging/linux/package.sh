#!/usr/bin/env bash
# Makes a .deb and a .tar.gz: package.sh <binary> <version> <out folder>
set -euo pipefail
binary=$1 version=$2 out=$3
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
id=xyz.nexmap.NexMap
stage="$(mktemp -d)"
trap 'rm -rf -- "${stage:?}"' EXIT
mkdir -p "$out"

install -Dm755 "$binary" "$stage/usr/bin/nexmap"
install -Dm644 "$here/$id.desktop" "$stage/usr/share/applications/$id.desktop"
install -Dm644 "$here/$id.xml" "$stage/usr/share/mime/packages/$id.xml"
install -Dm644 "$root/packaging/icon.svg" "$stage/usr/share/icons/hicolor/scalable/apps/$id.svg"
install -Dm644 "$root/LICENSE" "$stage/usr/share/doc/nexmap/copyright"
install -Dm644 "$root/crates/app/assets/fonts/OFL.txt" "$stage/usr/share/doc/nexmap/Geist-OFL.txt"

tar -C "$stage" --owner=0 --group=0 -czf "$out/nexmap-$version-linux-x86_64.tar.gz" usr

mkdir "$stage/DEBIAN"
cat >"$stage/DEBIAN/control" <<CONTROL
Package: nexmap
Version: $version
Architecture: amd64
Maintainer: NetBlueprints <noreply@github.com>
Homepage: https://github.com/NetBlueprints/nexmap
Section: graphics
Priority: optional
Depends: libc6 (>= 2.39), libasound2t64, libfontconfig1, libxkbcommon-x11-0, libx11-xcb1, libwayland-client0, libvulkan1
Description: Draw your network and see it think
 A private, offline designer for networks and server racks.
CONTROL
dpkg-deb --build --root-owner-group "$stage" "$out/nexmap-$version-linux-x86_64.deb"
