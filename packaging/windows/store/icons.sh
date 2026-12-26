#!/usr/bin/env bash
# Draws the tiles and icons Windows wants from an app of the Store, from NexMap's own mark.
# Run it again when packaging/icon.svg or packaging/document.svg changes. It needs
# rsvg-convert and ImageMagick.
#
# Windows shrinks a picture and never enlarges one well, so the sizes it asks for most are
# here and it takes the nearest: see "App icon construction" in Microsoft's documentation.
set -euo pipefail
cd "$(dirname "$0")"
mark=../../icon.svg document=../../document.svg out=icons
rm -rf "$out" && mkdir "$out"

draw() { rsvg-convert -w "$2" -h "$2" "$1" -o "$3"; }
# The mark on a clear tile: $1 name, $2 width, $3 height, $4 how much of the height it takes.
tile() {
  local scale width height size
  for scale in 100 200 400; do
    width=$(($2 * scale / 100)) height=$(($3 * scale / 100)) size=$(($3 * scale * $4 / 10000))
    draw "$mark" "$size" "$out/mark.png"
    magick -size "${width}x$height" xc:none "$out/mark.png" -gravity center -composite \
      -strip "$out/$1.scale-$scale.png"
  done
  rm "$out/mark.png"
}

tile Small 71 71 66
tile Square 150 150 50
tile Wide 310 150 50
tile Large 310 310 42
tile Store 50 50 100
tile App 44 44 100
for size in 16 20 24 32 40 48 64 96 256; do
  draw "$mark" "$size" "$out/App.targetsize-$size.png"
  # The mark has a ground of its own, so it needs none from Windows, light or dark.
  for look in unplated lightunplated; do
    cp "$out/App.targetsize-$size.png" "$out/App.targetsize-${size}_altform-$look.png"
  done
  draw "$document" "$size" "$out/Project.targetsize-$size.png"
done
cat "$mark" "$document" | sha256sum | cut -d' ' -f1 >"$out/drawn-from"
