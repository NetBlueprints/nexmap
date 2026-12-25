#!/usr/bin/env bash
# Makes the Linux packages: package.sh <binary> <version> <out folder>
#
#   .tar.gz, .deb and .rpm   need dpkg-deb and rpmbuild
#   .AppImage                needs APPIMAGETOOL and APPIMAGE_RUNTIME to name those files
#
# The files as they are installed are left in <out folder>/../stage, for Flatpak and Arch.
set -euo pipefail
binary="$(realpath "$1")" version=$2
mkdir -p "$3"
out="$(realpath "$3")"
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
id=xyz.nexmap.NexMap
arch="$(uname -m)"
name="nexmap-$version-linux-$arch"
case "$arch" in
  x86_64) debian=amd64 ;;
  aarch64) debian=arm64 ;;
  *) echo "No packages are made for $arch" >&2; exit 1 ;;
esac

stage="$out/../stage"
[[ -e "$stage" ]] && { echo "$stage is already there. Remove it first." >&2; exit 1; }
work="$(mktemp -d)"
trap 'rm -rf -- "${work:?}"' EXIT

install -Dm755 "$binary" "$stage/usr/bin/nexmap"
install -Dm644 "$here/$id.desktop" "$stage/usr/share/applications/$id.desktop"
install -Dm644 "$here/$id.metainfo.xml" "$stage/usr/share/metainfo/$id.metainfo.xml"
install -Dm644 "$here/$id.xml" "$stage/usr/share/mime/packages/$id.xml"
install -Dm644 "$root/packaging/icon.svg" "$stage/usr/share/icons/hicolor/scalable/apps/$id.svg"
install -Dm644 "$root/LICENSE" "$stage/usr/share/licenses/nexmap/LICENSE"
install -Dm644 "$root/crates/app/assets/fonts/OFL.txt" "$stage/usr/share/licenses/nexmap/Geist-OFL.txt"

echo "== archive"
tar -C "$stage" --owner=0 --group=0 -czf "$out/$name.tar.gz" usr

echo "== deb"
cp -r "$stage" "$work/deb"
install -Dm644 "$root/LICENSE" "$work/deb/usr/share/doc/nexmap/copyright"
mkdir "$work/deb/DEBIAN"
cat >"$work/deb/DEBIAN/control" <<CONTROL
Package: nexmap
Version: $version
Architecture: $debian
Maintainer: NetBlueprints <noreply@github.com>
Homepage: https://github.com/NetBlueprints/nexmap
Section: graphics
Priority: optional
Depends: libc6 (>= 2.35), libgcc-s1, libasound2t64 | libasound2, libxcb1, libxkbcommon0, libxkbcommon-x11-0
Recommends: libvulkan1, mesa-vulkan-drivers, xdg-desktop-portal
Description: Draw your network and see it think
 A private, offline designer for networks and server racks.
CONTROL
dpkg-deb --build --root-owner-group "$work/deb" "$out/$name.deb"

echo "== rpm"
cat >"$work/nexmap.spec" <<SPEC
Name: nexmap
Version: $version
Release: 1
Summary: Draw your network and see it think
License: MIT AND OFL-1.1
URL: https://github.com/NetBlueprints/nexmap
Recommends: vulkan-loader
Recommends: mesa-vulkan-drivers
Recommends: xdg-desktop-portal
%global debug_package %{nil}
%global __strip /bin/true
%global _build_id_links none

%description
A private, offline designer for networks and server racks.

%install
cp -a "$stage/." "%{buildroot}/"

%files
/usr/bin/nexmap
/usr/share/applications/$id.desktop
/usr/share/metainfo/$id.metainfo.xml
/usr/share/mime/packages/$id.xml
# Not every system has these, and then they are to go with the package.
%dir /usr/share/icons/hicolor
%dir /usr/share/icons/hicolor/scalable
%dir /usr/share/icons/hicolor/scalable/apps
/usr/share/icons/hicolor/scalable/apps/$id.svg
%license /usr/share/licenses/nexmap
SPEC
rpmbuild --quiet -bb --define "_topdir $work/rpm" "$work/nexmap.spec"
mv "$work/rpm/RPMS/$arch/"*.rpm "$out/$name.rpm"

if [[ -n "${APPIMAGETOOL:-}" ]]; then
  echo "== AppImage"
  app="$work/NexMap.AppDir"
  cp -r "$stage" "$app"
  # The rest of what it needs belongs to the system: sound, graphics and the C library.
  mkdir "$app/usr/lib"
  for library in libxkbcommon.so.0 libxkbcommon-x11.so.0 libxcb-xkb.so.1; do
    path="$(ldconfig -p | awk -v name="$library" '$1 == name { print $NF; exit }')"
    [[ -n "$path" ]] || { echo "$library is not installed" >&2; exit 1; }
    cp -L "$path" "$app/usr/lib/"
  done
  cp "$here/$id.desktop" "$root/packaging/icon.svg" "$app/"
  mv "$app/icon.svg" "$app/$id.svg"
  cat >"$app/AppRun" <<'RUN'
#!/bin/sh
here="$(dirname "$(readlink -f "$0")")"
# The system's own keyboard library knows its keyboard files best. Ours is for systems
# that have none.
if ! ldconfig -p 2>/dev/null | grep -q 'libxkbcommon-x11\.so\.0'; then
  export LD_LIBRARY_PATH="$here/usr/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
fi
exec "$here/usr/bin/nexmap" "$@"
RUN
  chmod +x "$app/AppRun"
  ARCH="$arch" "$APPIMAGETOOL" --appimage-extract-and-run --no-appstream \
    --runtime-file "$APPIMAGE_RUNTIME" "$app" "$out/$name.AppImage"
fi
