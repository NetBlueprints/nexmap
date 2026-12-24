#!/usr/bin/env bash
# Makes NexMap.app in a .dmg: package.sh <binary> <version> <out folder>
# Signed for this machine only. Notarising needs an Apple developer account.
set -euo pipefail
binary=$1 version=$2 out=$3
here="$(cd "$(dirname "$0")" && pwd)"
stage="$(mktemp -d)"
trap 'rm -rf -- "${stage:?}"' EXIT
mkdir -p "$out" "$stage/image" "$stage/NexMap.iconset"

app="$stage/image/NexMap.app/Contents"
mkdir -p "$app/MacOS" "$app/Resources"
cp "$binary" "$app/MacOS/nexmap"
sed "s/@VERSION@/$version/g" "$here/Info.plist" >"$app/Info.plist"
cp "$here/../../LICENSE" "$app/Resources/LICENSE.txt"
cp "$here/../../crates/app/assets/fonts/OFL.txt" "$app/Resources/Geist-OFL.txt"

for size in 16 32 128 256 512; do
  sips -z $size $size "$here/../icon.png" --out "$stage/NexMap.iconset/icon_${size}x${size}.png" >/dev/null
  sips -z $((size * 2)) $((size * 2)) "$here/../icon.png" --out "$stage/NexMap.iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$stage/NexMap.iconset" -o "$app/Resources/NexMap.icns"

codesign --force --deep --sign - "$stage/image/NexMap.app"
codesign --verify --strict "$stage/image/NexMap.app"
ln -s /Applications "$stage/image/Applications"
hdiutil create -volname NexMap -srcfolder "$stage/image" -ov -format UDZO \
  "$out/nexmap-$version-macos-$(uname -m).dmg"
