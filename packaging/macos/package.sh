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

# A picture behind the icons, sharp on every screen.
mkdir "$stage/image/.background"
cp "$here/background.png" "$stage/2x.png"
sips -s dpiWidth 144 -s dpiHeight 144 "$stage/2x.png" >/dev/null
sips -Z 640 -s dpiWidth 72 -s dpiHeight 72 "$stage/2x.png" --out "$stage/1x.png" >/dev/null
tiffutil -cathidpicheck "$stage/1x.png" "$stage/2x.png" -out "$stage/image/.background/background.tiff"

# Laid out while it can be written to, under the name it will have. See dmg.py.
hdiutil create -volname NexMap -srcfolder "$stage/image" -fs HFS+ -format UDRW -ov "$stage/open.dmg"
mount="$(hdiutil attach -readwrite -noverify -noautoopen -nobrowse "$stage/open.dmg" | sed -n 's/.*\(\/Volumes\/.*\)/\1/p')"
[[ "$mount" == /Volumes/NexMap ]] || { echo "It was opened as '$mount'" >&2; exit 1; }
python3 "$here/dmg.py" "$mount"
sync
hdiutil detach "$mount" || { sleep 5; hdiutil detach "$mount" -force; }
hdiutil convert "$stage/open.dmg" -format UDZO -ov -o "$out/nexmap-$version-macos-$(uname -m).dmg"
