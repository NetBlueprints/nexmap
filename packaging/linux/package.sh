#!/usr/bin/env bash
# Makes the Linux packages: package.sh <binary> <helper> <version> <out folder>
#
#   .tar.gz, .deb and .rpm   need dpkg-deb and rpmbuild
#   .AppImage                needs APPIMAGETOOL and APPIMAGE_RUNTIME to name those files
#
# <helper> is nexmap-install-update, which installs new versions as the administrator.
#
# The files as they are installed are left in <out folder>/../stage, for Flatpak and Arch.
# What only a package may bring along is in <out folder>/../system, for Arch.
set -euo pipefail
binary="$(realpath "$1")" helper="$(realpath "$2")" version=$3
mkdir -p "$4"
out="$(realpath "$4")"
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

stage="$out/../stage" system="$out/../system"
for folder in "$stage" "$system"; do
  [[ -e "$folder" ]] && { echo "$folder is already there. Remove it first." >&2; exit 1; }
done
work="$(mktemp -d)"
trap 'rm -rf -- "${work:?}"' EXIT

install -Dm755 "$binary" "$stage/usr/bin/nexmap"
install -Dm644 "$here/$id.desktop" "$stage/usr/share/applications/$id.desktop"
install -Dm644 "$here/$id.metainfo.xml" "$stage/usr/share/metainfo/$id.metainfo.xml"
install -Dm644 "$here/$id.xml" "$stage/usr/share/mime/packages/$id.xml"
install -Dm644 "$root/packaging/icon.svg" "$stage/usr/share/icons/hicolor/scalable/apps/$id.svg"
# Of a .nexmap file. The name has to begin with the id, or Flatpak would leave it out.
install -Dm644 "$root/packaging/document.svg" "$stage/usr/share/icons/hicolor/scalable/mimetypes/$id.document.svg"
install -Dm644 "$root/LICENSE" "$stage/usr/share/licenses/nexmap/LICENSE"
install -Dm644 "$root/crates/app/assets/fonts/OFL.txt" "$stage/usr/share/licenses/nexmap/Geist-OFL.txt"

# Only root can change these once a package has put them there.
install -Dm755 "$helper" "$system/usr/libexec/nexmap/install-update"
install -Dm644 "$here/$id.policy" "$system/usr/share/polkit-1/actions/$id.policy"

echo "== archive"
tar -C "$stage" --owner=0 --group=0 -czf "$out/$name.tar.gz" usr

echo "== deb"
cp -r "$stage" "$work/deb"
cp -r "$system/." "$work/deb/"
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
Depends: libc6 (>= 2.35), libgcc-s1, libasound2t64 | libasound2, libxcb1, libxkbcommon0, libxkbcommon-x11-0, desktop-file-utils, shared-mime-info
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
# Without these, no file manager learns that .nexmap files open with it.
Requires: desktop-file-utils
Requires: shared-mime-info
Recommends: vulkan-loader
Recommends: mesa-vulkan-drivers
Recommends: xdg-desktop-portal
%global debug_package %{nil}
%global __strip /bin/true
%global _build_id_links none

%description
A private, offline designer for networks and server racks.

%install
cp -a "$stage/." "$system/." "%{buildroot}/"

%files
%defattr(-,root,root,-)
/usr/bin/nexmap
/usr/libexec/nexmap
/usr/share/polkit-1/actions/$id.policy
/usr/share/applications/$id.desktop
/usr/share/metainfo/$id.metainfo.xml
/usr/share/mime/packages/$id.xml
# Not every system has these, and then they are to go with the package.
%dir /usr/share/polkit-1
%dir /usr/share/polkit-1/actions
%dir /usr/share/icons/hicolor
%dir /usr/share/icons/hicolor/scalable
%dir /usr/share/icons/hicolor/scalable/apps
%dir /usr/share/icons/hicolor/scalable/mimetypes
/usr/share/icons/hicolor/scalable/apps/$id.svg
/usr/share/icons/hicolor/scalable/mimetypes/$id.document.svg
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
