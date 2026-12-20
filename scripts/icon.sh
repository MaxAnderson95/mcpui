#!/bin/sh
set -eu
dir=target/mcpui.iconset
mkdir -p "$dir"
sips -s format png assets/mcpui.svg --out target/mark.png
for size in 16 32 128 256 512; do
  magick target/mark.png -resize "$size" "$dir/icon_${size}x${size}.png"
  magick target/mark.png -resize "$((size*2))" "$dir/icon_${size}x${size}@2x.png"
done
iconutil -c icns "$dir" -o assets/mcpui.icns
